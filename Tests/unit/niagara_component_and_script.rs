use std::sync::Arc;

use niagara::UNiagaraSystem;
use niagara::compiled_data::ENiagaraSimTarget;
use niagara::dataset::FNiagaraDataBuffer;
use niagara::niagara_component as ncomp;
use niagara::niagara_component_pool::ENCPoolMethod;
use niagara::niagara_constants as nconst;
use niagara::niagara_data_channel as ndc;
use niagara::niagara_data_channel_data as ndc_data;
use niagara::niagara_data_channel_variable::FNiagaraTypeDefinition;
use niagara::niagara_data_interface_rw as ndi_rw;
use niagara::niagara_gpu_instance_count_manager::FNiagaraGPUInstanceCountManager;
use niagara::niagara_script as nscript;

/// Verify canonical engine constants, attributes, dataset key stripping, and legacy renames.
fn test_niagara_constants_catalog() -> Result<(), String> {
    let cat = nconst::FNiagaraConstants::get();
    if cat.get_engine_constants().len() < 45 || cat.get_common_particle_attributes().len() < 38 {
        return Err("NiagaraConstants catalog size below expected minimum".to_string());
    }
    if cat.find_engine_constant("Engine.DeltaTime").is_none()
        || cat
            .find_static_switch_constant("Emitter.LocalSpace")
            .is_none()
        || !cat.is_engine_managed_attribute("Particles.UniqueID")
        || cat.is_engine_managed_attribute("Particles.Velocity")
    {
        return Err("NiagaraConstants lookup mismatch".to_string());
    }
    if cat
        .update_engine_constant("Effect Position")
        .map(|v| v.name.as_str())
        != Some("Engine.Owner.Position")
    {
        return Err("NiagaraConstants legacy rename mismatch".to_string());
    }
    let info_eng = cat.get_known_constant_info("Velocity", true);
    let info_attr = cat.get_known_constant_info("NormalizedAge", true);
    if info_eng.constant_type != nconst::ENiagaraKnownConstantType::Other
        || info_eng.constant_var.map(|v| v.name.as_str()) != Some("Engine.Owner.Velocity")
        || info_attr.constant_type != nconst::ENiagaraKnownConstantType::Attribute
        || info_attr.constant_var.map(|v| v.name.as_str()) != Some("Particles.NormalizedAge")
    {
        return Err("NiagaraConstants partial attribute lookup failed".to_string());
    }
    if nconst::FNiagaraConstants::get_attribute_as_particle_dataset_key("Particles.Position")
        != "Position"
        || nconst::FNiagaraConstants::get_attribute_as_emitter_dataset_key("Emitter.SpawnRate")
            != "SpawnRate"
    {
        return Err("NiagaraConstants dataset key stripping failed".to_string());
    }
    Ok(())
}

/// Verify DataChannelData accumulated writes, Game/CPU/GPU fan-out, and RT proxy double-buffering.
fn test_niagara_data_channel_data() -> Result<(), String> {
    let vars = vec![
        ndc::FNiagaraDataChannelNamedVariable::new("Strength", FNiagaraTypeDefinition::Float),
        ndc::FNiagaraDataChannelNamedVariable::new("Pos", FNiagaraTypeDefinition::Vector),
    ];
    let mut channel = ndc::UNiagaraDataChannel::new(7, "ImpactChannel", vars);
    channel.b_keep_previous_frame_data = true;
    channel.b_enforce_tick_group_read_write_order = true;
    channel.final_write_tick_group = ndc::ETickingGroup::DuringPhysics;
    channel.post_load();

    let mut data = ndc_data::FNiagaraDataChannelData::init(&channel, true);
    if !data.is_layout_valid(&channel) {
        return Err("DataChannelData layout should match owning channel".to_string());
    }
    data.begin_frame(&channel);

    let gd = data.get_game_data_for_write_gt(2, true, true, true);
    let idx = gd.append_elements(2);
    if idx != 0
        || !gd.write_vector("Pos", 0, [10.0, 20.0, 30.0])
        || !gd.write_vector("Pos", 1, [40.0, 50.0, 60.0])
    {
        return Err("DataChannelData game write failed".to_string());
    }

    let res = data.consume_publish_requests(&channel, ndc::ETickingGroup::PrePhysics);
    if res.requests_consumed != 1
        || !res.b_has_new_data
        || res.b_late_write_detected
        || res.new_game_elements != 2
        || data.get_game_data().num() != 2
        || data.get_game_data().read_vector("Pos", 1, false) != Some([40.0, 50.0, 60.0])
        || data
            .get_cpu_data(false)
            .map(FNiagaraDataBuffer::get_num_instances)
            != Some(2)
    {
        return Err("DataChannelData consume fan-out mismatch".to_string());
    }

    let _ = data.end_frame(&channel);
    let mut gpu_counts = FNiagaraGPUInstanceCountManager::default();
    let Some(proxy) = data.get_rt_proxy_mut() else {
        return Err("DataChannelData RT proxy missing".to_string());
    };
    proxy.add_gpu_allocation_for_next_tick(4);
    proxy.begin_frame(&mut gpu_counts);
    if proxy
        .curr_frame_data
        .as_ref()
        .map(FNiagaraDataBuffer::get_num_instances)
        != Some(6)
    {
        return Err("DataChannelDataProxy GPU buffer count mismatch".to_string());
    }
    if proxy.prepare_for_read_access(true).is_none()
        || proxy.prepare_for_write_access().is_some()
        || !proxy.b_warned_about_same_stage_rw
    {
        return Err("DataChannelDataProxy same-stage RW guard failed".to_string());
    }
    proxy.end_read_access(true);
    if proxy.prepare_for_write_access().is_none() {
        return Err("DataChannelDataProxy write access after read release failed".to_string());
    }
    proxy.end_write_access();
    proxy.on_removed_from_dispatcher(&mut gpu_counts);
    if !gpu_counts.has_entries_pending_free()
        || data
            .get_compiled_data(ENiagaraSimTarget::CPUSim)
            .id
            .name
            .is_empty()
    {
        return Err("DataChannelDataProxy dispatcher cleanup failed".to_string());
    }
    Ok(())
}

/// Verify Grid2D/Grid3D resolution methods, MAC staggered coordinates, and indirect dispatch batching.
fn test_niagara_data_interface_rw() -> Result<(), String> {
    let g3 = ndi_rw::UNiagaraDataInterfaceGrid3D {
        set_resolution_method: ndi_rw::ESetResolutionMethod::MaxAxis,
        num_cells_max_axis: 20,
        world_bbox_size: [200.0, 100.0, 50.0],
        ..ndi_rw::UNiagaraDataInterfaceGrid3D::default()
    };
    if g3.resolve_num_cells() != [20, 10, 5] {
        return Err("Grid3D MaxAxis resolution mismatch".to_string());
    }
    let linear = g3.index_to_linear([3, 4, 2]);
    let unit = g3.index_to_unit([3.0, 4.0, 2.0]);
    if g3.linear_to_index(linear) != [3, 4, 2] || g3.unit_to_index(unit) != [3, 4, 2] {
        return Err("Grid3D index round-trip failed".to_string());
    }

    let g2 = ndi_rw::UNiagaraDataInterfaceGrid2D {
        num_cells_x: 4,
        num_cells_y: 8,
        ..ndi_rw::UNiagaraDataInterfaceGrid2D::default()
    };
    let sx = g2.index_to_unit_staggered_x([1.0, 2.0]);
    let sy = g2.index_to_unit_staggered_y([1.0, 2.0]);
    if (sx[0] - 0.25).abs() > 1e-6
        || (sx[1] - 2.5 / 8.0).abs() > 1e-6
        || (sy[0] - 1.5 / 4.0).abs() > 1e-6
        || (sy[1] - 0.25).abs() > 1e-6
    {
        return Err("Grid2D MAC staggered coordinate mismatch".to_string());
    }

    let mut ctx = ndi_rw::FNDIGpuComputeDispatchArgsGenContext::new(42, [64, 1, 1]);
    for i in 0..(ndi_rw::DISPATCH_INDIRECT_BATCH_SIZE as u32 + 2) {
        let _ = ctx.create_indirect([i, u32::MAX, u32::MAX]);
    }
    if ctx.flushed_pass_count() != 1 || ctx.flush_pass().len() != 2 || ctx.flushed_pass_count() != 2
    {
        return Err("DispatchArgsGenContext batch flush mismatch".to_string());
    }
    Ok(())
}

/// Verify NiagaraScript version constraints, RLE bytecode compression, and usage helpers.
fn test_niagara_script() -> Result<(), String> {
    let dep_min = nscript::FNiagaraModuleDependency {
        required_version: "1.2+".to_string(),
        ..nscript::FNiagaraModuleDependency::default()
    };
    let dep_range = nscript::FNiagaraModuleDependency {
        required_version: "1.0-2.5".to_string(),
        ..nscript::FNiagaraModuleDependency::default()
    };
    if !dep_min.is_version_allowed(nscript::FNiagaraAssetVersion {
        major_version: 1,
        minor_version: 5,
    }) || dep_min.is_version_allowed(nscript::FNiagaraAssetVersion {
        major_version: 1,
        minor_version: 1,
    }) || !dep_range.is_version_allowed(nscript::FNiagaraAssetVersion {
        major_version: 2,
        minor_version: 0,
    }) || dep_range.is_version_allowed(nscript::FNiagaraAssetVersion {
        major_version: 3,
        minor_version: 0,
    }) {
        return Err("NiagaraModuleDependency version parsing failed".to_string());
    }

    let mut script = nscript::UNiagaraScript::new(
        "ParticleSpawn",
        nscript::ENiagaraScriptUsage::ParticleSpawnScriptInterpolated,
    );
    if !script.is_particle_spawn_script()
        || !script.is_equivalent_usage(nscript::ENiagaraScriptUsage::ParticleSpawnScript)
        || !script.can_be_run_on_gpu()
    {
        return Err("NiagaraScript usage classification failed".to_string());
    }

    let mut payload = vec![0x00u8; 64];
    payload.extend_from_slice(&[1, 2, 3, 4, 5, 5, 5, 5, 5, 5, 9]);
    script
        .vm_executable_data
        .byte_code
        .set_data(payload.clone());
    script.vm_executable_data.last_compile_status = nscript::ENiagaraScriptCompileStatus::UpToDate;
    if !script.is_ready_to_run()
        || !script.vm_executable_data.byte_code.compress()
        || !script.vm_executable_data.byte_code.is_compressed()
        || script.vm_executable_data.byte_code.get_length() >= payload.len()
        || !script.vm_executable_data.byte_code.uncompress()
        || script.vm_executable_data.byte_code.get_data() != payload.as_slice()
    {
        return Err("NiagaraVMExecutableByteCode RLE round-trip failed".to_string());
    }
    Ok(())
}

/// Verify UNiagaraComponent user redirection, solo reasons, desired-age seeking, and pooling.
fn test_niagara_component() -> Result<(), String> {
    let sys = Arc::new(UNiagaraSystem::default());
    let mut comp = ncomp::UNiagaraComponent::with_asset(sys);
    comp.set_variable_float("SpawnRate", 42.5);
    if comp.override_parameters.get("User.SpawnRate")
        != Some(&ncomp::FNiagaraUserParameterValue::Float(42.5))
        || comp.override_parameters.get("SpawnRate")
            != Some(&ncomp::FNiagaraUserParameterValue::Float(42.5))
    {
        return Err("NiagaraComponent user parameter redirection failed".to_string());
    }

    comp.set_emitter_enable("Sparks", false);
    if comp.is_emitter_enabled("Sparks") {
        return Err("NiagaraComponent emitter disable failed".to_string());
    }
    comp.set_emitter_enable("Sparks", true);

    comp.age_update_mode = ncomp::ENiagaraAgeUpdateMode::DesiredAge;
    comp.set_seek_delta(0.1);
    comp.max_sim_time = 0.25;
    comp.set_desired_age(0.5);
    if !comp.requires_solo_mode()
        || !comp
            .get_solo_reasons()
            .contains(ncomp::ENiagaraSoloReason::DESIRED_AGE)
    {
        return Err("NiagaraComponent solo mode detection failed".to_string());
    }

    comp.activate(true);
    let steps1 = comp.tick_component(0.016);
    if steps1 != 3 || !comp.b_is_seeking || (comp.current_age() - 0.3).abs() > 1e-4 {
        return Err("NiagaraComponent bounded desired-age seek step 1 failed".to_string());
    }
    let steps2 = comp.tick_component(0.016);
    if steps2 != 2 || comp.b_is_seeking || (comp.current_age() - 0.5).abs() > 1e-4 {
        return Err("NiagaraComponent bounded desired-age seek step 2 failed".to_string());
    }
    comp.set_desired_age(0.15);
    let steps3 = comp.tick_component(0.016);
    if steps3 != 2 || (comp.current_age() - 0.15).abs() > 1e-4 {
        return Err("NiagaraComponent backwards seek reset failed".to_string());
    }

    comp.pooling_method = ENCPoolMethod::AutoRelease;
    comp.release_to_pool();
    if !comp.b_released_to_pool
        || comp.pooling_method != ENCPoolMethod::FreeInPool
        || !comp.is_complete()
    {
        return Err("NiagaraComponent release_to_pool failed".to_string());
    }
    comp.on_pooled_reuse(ENCPoolMethod::ManualRelease);
    if !comp.override_parameters.is_empty() || comp.pooling_method != ENCPoolMethod::ManualRelease {
        return Err("NiagaraComponent on_pooled_reuse failed".to_string());
    }
    Ok(())
}

/// Run all NiagaraConstants, DataChannelData, DataInterfaceRW, Script, and Component tests.
pub fn run() -> Result<(), String> {
    test_niagara_constants_catalog()?;
    test_niagara_data_channel_data()?;
    test_niagara_data_interface_rw()?;
    test_niagara_script()?;
    test_niagara_component()?;
    niagara_skelmesh_and_dispatch::run()?;
    Ok(())
}

#[path = "niagara_skelmesh_and_dispatch.rs"]
mod niagara_skelmesh_and_dispatch;
