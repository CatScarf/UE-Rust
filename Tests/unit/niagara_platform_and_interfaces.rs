#[path = "niagara_data_channels_and_pool.rs"]
mod niagara_data_channels_and_pool;

use niagara::array_niagara_id::FNiagaraID;
use niagara::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use niagara::data_set_accessor::store_half;
use niagara::dataset::FNiagaraDataSet;
use niagara::niagara_audio_player as audio_di;
use niagara::niagara_effect_type as eff;
use niagara::niagara_neighbor_query as nq;
use niagara::niagara_parameter_collection as npc;
use niagara::niagara_particle_read as pread;
use niagara::niagara_platform_set as ps;
use std::sync::{Arc, Mutex};

/// Port UE 6 `NiagaraScalabilitySettingsTests.cpp` for `FNiagaraPlatformSet` and `UNiagaraEffectType`.
fn verify_platform_set_and_scalability() -> Result<(), String> {
    let level_a = 0;
    let level_b = 1;
    let mask_a = ps::FNiagaraPlatformSet::create_quality_level_mask(level_a);
    let mask_b = ps::FNiagaraPlatformSet::create_quality_level_mask(level_b);
    assert_eq!(ps::FNiagaraPlatformSet::quality_level_from_mask(mask_b), 1);
    assert_eq!(ps::FNiagaraPlatformSet::get_full_quality_level_mask(4), 0xF);

    let only_a = ps::FNiagaraPlatformSet::with_quality_mask(mask_a);
    let only_b = ps::FNiagaraPlatformSet::with_quality_mask(mask_b);

    ps::FNiagaraPlatformSet::set_niagara_quality_level_override(level_a);
    assert!(only_a.is_active());
    assert!(!only_b.is_active());

    ps::FNiagaraPlatformSet::set_niagara_quality_level_override(level_b);
    assert!(!only_a.is_active());
    assert!(only_b.is_active());

    // SetEnabledForEffectQuality mutates only the target bit.
    let mut mut_set = ps::FNiagaraPlatformSet::with_quality_mask(mask_b);
    assert!(!mut_set.is_enabled_for_quality_level(level_a));
    assert!(mut_set.is_enabled_for_quality_level(level_b));
    mut_set.set_enabled_for_effect_quality(level_a, true);
    mut_set.set_enabled_for_effect_quality(level_b, false);
    assert!(mut_set.is_enabled_for_quality_level(level_a));
    assert!(!mut_set.is_enabled_for_quality_level(level_b));
    assert_eq!(mut_set.quality_level_mask, mask_a);

    // Device profile overrides, CVar conditions, redirects, and conflict detection.
    let mut prof_set = ps::FNiagaraPlatformSet::with_quality_mask(mask_a);
    prof_set.set_device_profile_state(
        "MobileLow",
        level_b,
        ps::ENiagaraPlatformSelectionState::Enabled,
    );
    assert!(prof_set.is_enabled(Some("MobileLow"), level_b).b_is_active);
    assert!(!prof_set.is_enabled(Some("Desktop"), level_b).b_is_active);

    ps::FNiagaraPlatformSet::set_cvar("fx.TestEnabled", ps::FNiagaraCVarValue::Int(2));
    prof_set
        .cvar_conditions
        .push(ps::FNiagaraPlatformSetCVarCondition {
            cvar_name: "fx.TestEnabled".to_string(),
            min_int: 3,
            b_use_min_int: true,
            fail_response: ps::ENiagaraCVarConditionResponse::Disable,
            ..ps::FNiagaraPlatformSetCVarCondition::default()
        });
    assert!(!prof_set.is_enabled(Some("MobileLow"), level_b).b_is_active);
    ps::FNiagaraPlatformSet::set_cvar("fx.TestEnabled", ps::FNiagaraCVarValue::Int(5));
    assert!(prof_set.is_enabled(Some("MobileLow"), level_b).b_is_active);
    ps::FNiagaraPlatformSet::remove_cvar("fx.TestEnabled");

    let set_both = ps::FNiagaraPlatformSet::with_quality_mask(mask_a | mask_b);
    let conflicts =
        ps::FNiagaraPlatformSet::gather_conflicts(&[&only_a, &set_both], 2, &["Desktop"]);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].conflicts[0].quality_level_mask, mask_a);

    // UNiagaraEffectType resolves the entry active at the current quality level + selective overrides.
    let mut effect_type = eff::UNiagaraEffectType::default();
    effect_type.platform_system_entries.push((
        ps::FNiagaraPlatformSet::with_quality_mask(mask_a),
        eff::FNiagaraSystemScalabilitySettings {
            b_cull_by_distance: true,
            max_distance: 1000.0,
            b_cull_max_instance_count: true,
            max_instances: 3,
            b_cull_per_system_max_instance_count: true,
            max_system_instances: 9,
            ..eff::FNiagaraSystemScalabilitySettings::default()
        },
    ));
    effect_type.platform_system_entries.push((
        ps::FNiagaraPlatformSet::with_quality_mask(mask_b),
        eff::FNiagaraSystemScalabilitySettings {
            b_cull_by_distance: true,
            max_distance: 2000.0,
            b_cull_max_instance_count: true,
            max_instances: 7,
            b_cull_per_system_max_instance_count: true,
            max_system_instances: 9,
            ..eff::FNiagaraSystemScalabilitySettings::default()
        },
    ));
    effect_type.platform_emitter_entries.push((
        ps::FNiagaraPlatformSet::with_quality_mask(mask_a),
        eff::FNiagaraEmitterScalabilitySettings {
            b_scale_spawn_count: true,
            spawn_count_scale: 0.25,
            ..eff::FNiagaraEmitterScalabilitySettings::default()
        },
    ));
    effect_type.platform_emitter_entries.push((
        ps::FNiagaraPlatformSet::with_quality_mask(mask_b),
        eff::FNiagaraEmitterScalabilitySettings {
            b_scale_spawn_count: true,
            spawn_count_scale: 0.75,
            ..eff::FNiagaraEmitterScalabilitySettings::default()
        },
    ));

    ps::FNiagaraPlatformSet::set_niagara_quality_level_override(level_a);
    assert_eq!(
        effect_type
            .get_active_system_scalability_settings()
            .max_distance,
        1000.0
    );
    assert_eq!(
        effect_type
            .get_active_system_scalability_settings()
            .max_instances,
        3
    );
    assert_eq!(
        effect_type
            .get_active_emitter_scalability_settings()
            .spawn_count_scale,
        0.25
    );

    ps::FNiagaraPlatformSet::set_niagara_quality_level_override(level_b);
    assert_eq!(
        effect_type
            .get_active_system_scalability_settings()
            .max_distance,
        2000.0
    );
    assert_eq!(
        effect_type
            .get_active_system_scalability_settings()
            .max_instances,
        7
    );
    assert_eq!(
        effect_type
            .get_active_emitter_scalability_settings()
            .spawn_count_scale,
        0.75
    );

    // System override replaces ONLY enabled field groups.
    let overrides = [eff::FNiagaraSystemScalabilityOverride {
        platforms: ps::FNiagaraPlatformSet::with_quality_mask(mask_b),
        b_override_distance_settings: true,
        b_cull_by_distance: false,
        max_distance: 4000.0,
        b_override_instance_count_settings: false,
        b_cull_max_instance_count: false,
        max_instances: 50,
        b_override_per_system_instance_count_settings: false,
        b_cull_per_system_max_instance_count: false,
        max_system_instances: 60,
    }];
    let resolved = effect_type.resolve_system_scalability_with_overrides(&overrides);
    assert_eq!(resolved.max_distance, 4000.0);
    assert!(!resolved.b_cull_by_distance);
    assert_eq!(resolved.max_instances, 7);
    assert!(resolved.b_cull_max_instance_count);
    assert_eq!(resolved.max_system_instances, 9);

    // Clear override and verify CVar quality level drives resolution directly.
    ps::FNiagaraPlatformSet::clear_niagara_quality_level_override();
    ps::FNiagaraPlatformSet::set_cvar_quality_level(level_a);
    assert_eq!(
        effect_type
            .get_active_system_scalability_settings()
            .max_distance,
        1000.0
    );
    ps::FNiagaraPlatformSet::set_cvar_quality_level(level_b);
    assert_eq!(
        effect_type
            .get_active_system_scalability_settings()
            .max_distance,
        2000.0
    );
    ps::FNiagaraPlatformSet::set_cvar_quality_level(3);
    Ok(())
}

/// Verify `UNiagaraParameterCollection` & `UNiagaraParameterCollectionInstance` overrides & MPC ticks.
fn verify_parameter_collection() -> Result<(), String> {
    let col = Arc::new(Mutex::new(npc::UNiagaraParameterCollection::new("Weather")));
    {
        let mut c = col.lock().unwrap_or_else(|p| p.into_inner());
        assert_eq!(c.get_full_namespace(), "NPC.Weather.");
        c.add_parameter("WindSpeed", npc::ENiagaraParameterValue::Float(5.0));
        c.add_parameter(
            "Tint",
            npc::ENiagaraParameterValue::Color([1.0, 0.5, 0.25, 1.0]),
        );
        assert_eq!(
            c.friendly_name_from_parameter_name("NPC.Weather.WindSpeed"),
            "WindSpeed"
        );
    }

    let mut inst = npc::UNiagaraParameterCollectionInstance::new(Some(Arc::clone(&col)));
    assert_eq!(inst.get_float_parameter("WindSpeed"), 5.0);
    assert!(!inst.overrides_parameter("WindSpeed"));

    inst.set_float_parameter("WindSpeed", 12.5);
    assert!(inst.overrides_parameter("WindSpeed"));
    assert_eq!(inst.get_float_parameter("WindSpeed"), 12.5);

    // Updating collection default does not clobber overridden value, but refreshes non-overridden color.
    {
        let mut c = col.lock().unwrap_or_else(|p| p.into_inner());
        c.add_parameter("WindSpeed", npc::ENiagaraParameterValue::Float(2.0));
        c.add_parameter(
            "Tint",
            npc::ENiagaraParameterValue::Color([0.0, 1.0, 0.0, 1.0]),
        );
    }
    inst.sync_with_collection();
    assert_eq!(inst.get_float_parameter("WindSpeed"), 12.5);
    assert_eq!(inst.get_color_parameter("Tint"), [0.0, 1.0, 0.0, 1.0]);

    // External MPC dirty queues apply on tick.
    inst.enqueue_dirty_scalar("WindSpeed", 25.0);
    inst.enqueue_dirty_vector("Tint", [0.2, 0.4, 0.6, 1.0]);
    inst.tick();
    assert_eq!(inst.get_float_parameter("WindSpeed"), 25.0);
    assert_eq!(inst.get_color_parameter("Tint"), [0.2, 0.4, 0.6, 1.0]);
    Ok(())
}

/// Verify `UNiagaraDataInterfaceParticleRead` over a live `FNiagaraDataSet` with persistent IDs and half-floats.
fn verify_particle_read_di() -> Result<(), String> {
    let mut compiled = FNiagaraDataSetCompiledData::new();
    compiled.requires_persistent_ids = true;
    compiled.variables.push(FNiagaraVariableBase {
        name: "Position".to_string(),
        type_name: "Position".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 3,
            int32_components: 0,
            half_components: 0,
        },
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "Color".to_string(),
        type_name: "HalfVec4".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 0,
            half_components: 4,
        },
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "ID".to_string(),
        type_name: "FNiagaraID".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 2,
            half_components: 0,
        },
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "Alive".to_string(),
        type_name: "Bool".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 1,
            half_components: 0,
        },
    });
    compiled.build_layout();

    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(Arc::new(compiled)), 3);
    {
        let buf = ds
            .get_current_data_mut()
            .ok_or_else(|| "Missing current buffer".to_string())?;
        buf.allocate(3, false);
        buf.set_num_instances(3);
        buf.set_num_spawned_instances(1);
        buf.get_id_table_mut().resize(10, -1);
        buf.get_id_table_mut()[7] = 2;

        for (c, v) in [10.0f32, 20.0, 30.0].into_iter().enumerate() {
            if let Some(comp) = buf.get_float_component_mut(c) {
                comp[2] = v.to_bits();
            }
        }
        for (c, v) in [0.5f32, 0.25, 1.0, 1.0].into_iter().enumerate() {
            if let Some(comp) = buf.get_half_component_mut(c) {
                comp[2] = u32::from(store_half(v));
            }
        }
        for (c, v) in [7i32, 42, 1].into_iter().enumerate() {
            if let Some(comp) = buf.get_int32_component_mut(c) {
                comp[2] = v as u32;
            }
        }
    }

    let reader = pread::UNiagaraDataInterfaceParticleRead::new_for_emitter("SourceEmitter");
    assert!(reader.has_internal_attribute_reads("Follower", "SourceEmitter"));
    assert_eq!(reader.get_num_particles(&ds), 3);
    assert_eq!(reader.get_num_spawned_particles(&ds), 1);
    let spawned_id = reader
        .get_spawned_id_at_index(&ds, 0)
        .ok_or_else(|| "Missing spawned ID".to_string())?;
    assert_eq!(
        spawned_id,
        FNiagaraID {
            index: 7,
            acquire_tag: 42
        }
    );
    assert_eq!(reader.get_particle_index(&ds, spawned_id), 2);
    assert_eq!(
        reader.get_particle_index(
            &ds,
            FNiagaraID {
                index: 7,
                acquire_tag: 99
            }
        ),
        -1
    );
    assert_eq!(
        reader.read_position(&ds, "Position", spawned_id),
        Some([10.0, 20.0, 30.0])
    );
    let color = reader
        .read_color(&ds, "Color", spawned_id)
        .ok_or_else(|| "Missing half color".to_string())?;
    assert!((color[0] - 0.5).abs() < 1.0e-3 && (color[1] - 0.25).abs() < 1.0e-3);
    assert_eq!(reader.read_bool(&ds, "Alive", spawned_id), Some(true));
    Ok(())
}

/// Verify `UNiagaraDataInterfaceNeighborQuery` counting-sort histogram, prefix sum, scatter, and queries.
fn verify_neighbor_query_di() -> Result<(), String> {
    let mut di = nq::UNiagaraDataInterfaceNeighborQuery::default();
    assert!(di.set_num_cells(4, 4, 4, 1));
    assert!(!di.set_num_cells(1024, 1024, 1024, 1));
    assert_eq!(
        di.unit_to_cell_corner_float_index([0.5, 0.25, 0.75]),
        [2.0, 1.0, 3.0]
    );

    let mut rt = di.create_instance_data(4);
    rt.clear_stage();
    assert!(rt.add_particle(true, [1.2, 1.1, 1.9], 10, 100));
    assert!(rt.add_particle(true, [1.8, 1.4, 1.0], 11, 101));
    assert!(rt.add_particle(true, [3.1, 2.2, 0.5], 12, 102));
    assert!(rt.add_particle(false, [0.0, 0.0, 0.0], 13, 103));
    rt.build_sorted_lists();

    assert_eq!(rt.get_particle_neighbor_count(1, 1, 1), 2);
    assert_eq!(rt.get_particle_neighbor(1, 1, 1, 0), (10, 100));
    assert_eq!(rt.get_particle_neighbor(1, 1, 1, 1), (11, 101));
    assert_eq!(rt.get_particle_neighbor_count(3, 2, 0), 1);
    assert_eq!(rt.get_particle_neighbor(3, 2, 0, 0), (12, 102));
    // Disabled particle lands in trailing out-of-grid bucket (last entry of GetSortedParticle).
    let (last_idx, last_tag, num_sorted) = rt.get_sorted_particle(3);
    assert_eq!((last_idx, last_tag, num_sorted), (13, 103, 4));

    // 2x2x2 overlapped cell insertion.
    let mut di_overlap = nq::UNiagaraDataInterfaceNeighborQuery::default();
    assert!(di_overlap.set_num_cells(4, 4, 4, 8));
    let mut rt_ov = di_overlap.create_instance_data(1);
    rt_ov.clear_stage();
    assert!(rt_ov.add_particle_to_overlapped_cells(true, [1.0, 1.0, 1.0], 77, 5));
    rt_ov.build_sorted_lists();
    assert_eq!(rt_ov.get_particle_neighbor_count(1, 1, 1), 1);
    assert_eq!(rt_ov.get_particle_neighbor_count(2, 2, 2), 1);
    Ok(())
}

/// Verify `UNiagaraDataInterfaceAudioPlayer` play cap, initial params, persistent updates, and auto-pruning.
fn verify_audio_player_di() -> Result<(), String> {
    let di = audio_di::UNiagaraDataInterfaceAudioPlayer {
        sound_to_play: Some("SFX_Spark".to_string()),
        b_sound_is_looping: false,
        parameter_names: vec!["Intensity".to_string()],
        b_limit_plays_per_tick: true,
        max_plays_per_tick: 2,
        ..audio_di::UNiagaraDataInterfaceAudioPlayer::default()
    };
    let mut inst = di.init_per_instance_data();
    for pid in 0..5 {
        di.set_initial_parameter(
            &inst,
            true,
            pid,
            0,
            audio_di::ENiagaraAudioParamValue::Float(pid as f32 * 0.25),
        );
        assert!(di.play_one_shot_audio(
            &inst,
            true,
            audio_di::FAudioParticleData {
                particle_id: pid,
                volume: 0.8,
                ..audio_di::FAudioParticleData::default()
            }
        ));
    }
    let h1 = di.play_persistent_audio(
        &inst,
        true,
        0,
        audio_di::FAudioParticleData {
            position: [1.0, 2.0, 3.0],
            ..audio_di::FAudioParticleData::default()
        },
    );
    let h2 = di.play_persistent_audio(
        &inst,
        true,
        0,
        audio_di::FAudioParticleData {
            position: [4.0, 5.0, 6.0],
            ..audio_di::FAudioParticleData::default()
        },
    );
    di.enqueue_persistent_action(
        &inst,
        audio_di::EPersistentAudioAction::UpdateVolume {
            handle: h1,
            volume: 0.4,
        },
    );
    di.per_instance_tick_post_simulate(&mut inst, true);

    // Enforces max_plays_per_tick = 2 and keeps initial params attached.
    assert_eq!(inst.played_one_shots.len(), 2);
    assert_eq!(inst.played_one_shots[0].initial_params.len(), 1);
    assert_eq!(inst.persistent_audio_mapping.len(), 2);
    assert_eq!(inst.persistent_audio_mapping[&h1].volume, 0.4);

    // Next tick refreshes only h1 -> h2 is automatically stopped & pruned.
    let _ = di.play_persistent_audio(
        &inst,
        true,
        h1,
        audio_di::FAudioParticleData {
            position: [1.0, 2.0, 3.0],
            volume: 0.4,
            ..audio_di::FAudioParticleData::default()
        },
    );
    di.per_instance_tick_post_simulate(&mut inst, true);
    assert_eq!(inst.persistent_audio_mapping.len(), 1);
    assert_eq!(inst.stopped_persistent_handles, vec![h2]);
    Ok(())
}

/// Run all Batch 10 Niagara PlatformSet, ParameterCollection, ParticleRead, NeighborQuery, and AudioPlayer tests.
pub fn run() -> Result<(), String> {
    verify_platform_set_and_scalability().map_err(|e| format!("PlatformSet/Scalability: {e}"))?;
    verify_parameter_collection().map_err(|e| format!("ParameterCollection: {e}"))?;
    verify_particle_read_di().map_err(|e| format!("ParticleRead DI: {e}"))?;
    verify_neighbor_query_di().map_err(|e| format!("NeighborQuery DI: {e}"))?;
    verify_audio_player_di().map_err(|e| format!("AudioPlayer DI: {e}"))?;
    niagara_data_channels_and_pool::run()
        .map_err(|e| format!("DataChannels/Pool/SimCache: {e}"))?;
    Ok(())
}
