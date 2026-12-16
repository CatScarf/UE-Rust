#[path = "niagara_gpu_counts_and_collision.rs"]
mod niagara_gpu_counts_and_collision;

use std::sync::{Arc, Mutex};

use niagara::niagara_component_pool::{
    ENCPoolMethod, ENiagaraPoolWorldType, FNiagaraSystemPoolConfig, FNiagaraSystemTemplateId,
};
use niagara::niagara_data_channel::ETickingGroup;
use niagara::niagara_data_table as dt;
use niagara::niagara_effect_type as effect;
use niagara::niagara_memory_buffer as mem_buf;
use niagara::niagara_parameter_collection::{ENiagaraParameterValue, UNiagaraParameterCollection};
use niagara::niagara_render_target_volume as rt_vol;
use niagara::niagara_scalability_manager::{
    FNiagaraScalabilityManager, max_scalability_updates_per_frame, scalability_update_period,
};
use niagara::niagara_world_manager::{
    ENiagaraWorldManagerTickPass, FNiagaraCachedViewInfo, FNiagaraWorldManager,
};

/// Verify `FNiagaraScalabilityManager` cadence, significance culling, instance limits, and swap-remove.
fn test_scalability_manager() -> Result<(), String> {
    if (scalability_update_period(effect::ENiagaraScalabilityUpdateFrequency::High) - 0.25).abs()
        > 1e-6
        || (scalability_update_period(effect::ENiagaraScalabilityUpdateFrequency::Medium) - 0.5)
            .abs()
            > 1e-6
        || (scalability_update_period(effect::ENiagaraScalabilityUpdateFrequency::Low) - 1.0).abs()
            > 1e-6
    {
        return Err("Scalability update period constants mismatch".to_string());
    }
    if max_scalability_updates_per_frame(
        effect::ENiagaraScalabilityUpdateFrequency::Low,
        100,
        0.1,
        50,
    ) != 10
    {
        return Err("max_scalability_updates_per_frame proportionality mismatch".to_string());
    }

    let settings = effect::FNiagaraSystemScalabilitySettings {
        b_active_on_platform: true,
        b_cull_by_distance: true,
        max_distance: 100.0,
        b_cull_max_instance_count: true,
        max_instances: 2,
        ..Default::default()
    };
    let effect_type = effect::UNiagaraEffectType {
        update_frequency: effect::ENiagaraScalabilityUpdateFrequency::Continuous,
        cull_reaction: effect::ENiagaraCullReaction::DeactivateImmediate,
        significance_handler: effect::ENiagaraSignificanceHandler::Distance,
        system_scalability_settings: vec![settings],
        ..Default::default()
    };

    let mut mgr = FNiagaraScalabilityManager::new(effect_type);
    // Register 4 instances: distances 10 (keep), 20 (keep), 50 (culled by max_instances=2), 150 (culled by distance)
    let h_near = mgr.register(
        1,
        effect::FNiagaraScalabilityManagedEntry {
            lod_distance: 10.0,
            ..Default::default()
        },
    );
    let h_mid = mgr.register(
        1,
        effect::FNiagaraScalabilityManagedEntry {
            lod_distance: 20.0,
            ..Default::default()
        },
    );
    let h_excess = mgr.register(
        1,
        effect::FNiagaraScalabilityManagedEntry {
            lod_distance: 50.0,
            ..Default::default()
        },
    );
    let h_far = mgr.register(
        1,
        effect::FNiagaraScalabilityManagedEntry {
            lod_distance: 150.0,
            ..Default::default()
        },
    );

    let transitions = mgr.update(0.016, 1.0, 0.0, false);
    if transitions.len() != 2
        || mgr.get_state(h_near).is_none_or(|s| s.b_culled)
        || mgr.get_state(h_mid).is_none_or(|s| s.b_culled)
        || mgr
            .get_state(h_excess)
            .is_none_or(|s| !s.b_culled_by_instance_count)
        || mgr.get_state(h_far).is_none_or(|s| !s.b_culled_by_distance)
        || mgr.system_instance_count(1) != 2
    {
        return Err("ScalabilityManager significance/distance culling mismatch".to_string());
    }

    // Unregister h_near via swap-remove -> h_far remains intact & addressable
    if !mgr.unregister(h_near) || mgr.owns_handle(h_near) || !mgr.owns_handle(h_far) {
        return Err("ScalabilityManager swap-remove handle reindexing failed".to_string());
    }
    Ok(())
}

/// Verify `FNiagaraWorldManager` LOD distance, pre-culling, parameter collections, pooling, and full tick lifecycle.
fn test_world_manager() -> Result<(), String> {
    let mut world = FNiagaraWorldManager::new(ENiagaraPoolWorldType::Game);
    world.set_cached_views(vec![
        FNiagaraCachedViewInfo {
            view_origin: [0.0, 0.0, 0.0],
            view_forward: [1.0, 0.0, 0.0],
            max_view_distance: 1000.0,
        },
        FNiagaraCachedViewInfo {
            view_origin: [100.0, 0.0, 0.0],
            view_forward: [1.0, 0.0, 0.0],
            max_view_distance: 1000.0,
        },
    ]);
    if (world.get_lod_distance([90.0, 0.0, 0.0]) - 10.0).abs() > 1e-6 {
        return Err("GetLODDistance did not pick nearest viewpoint".to_string());
    }

    let settings = effect::FNiagaraSystemScalabilitySettings {
        b_active_on_platform: true,
        b_cull_by_distance: true,
        max_distance: 50.0,
        ..Default::default()
    };
    let eff = effect::UNiagaraEffectType {
        system_scalability_settings: vec![settings],
        ..Default::default()
    };
    if world.should_pre_cull(1, &eff, 10, [30.0, 0.0, 0.0])
        || !world.should_pre_cull(1, &eff, 10, [200.0, 0.0, 0.0])
    {
        return Err("WorldManager should_pre_cull distance check failed".to_string());
    }

    // Parameter collection ticking + component pooling + frame lifecycle
    let mut npc = UNiagaraParameterCollection::new("Weather");
    npc.add_parameter("Wind", ENiagaraParameterValue::Float(2.0));
    let npc_arc = Arc::new(Mutex::new(npc));
    {
        let inst = world.get_parameter_collection(Arc::clone(&npc_arc));
        inst.set_overrides_parameter("Wind", true);
        inst.set_float_parameter("Wind", 9.5);
    }
    let cfg = FNiagaraSystemPoolConfig {
        template_id: FNiagaraSystemTemplateId(7),
        max_pool_size: 4,
        pool_prime_size: 0,
        b_fully_loaded: true,
    };
    let comp =
        world
            .component_pool
            .create_world_particle_system(cfg, ENCPoolMethod::ManualRelease, 0.0);

    world.tick_start(0.016);
    world.tick(
        ENiagaraWorldManagerTickPass::NoneOverlapping,
        ETickingGroup::PrePhysics,
        0.016,
        |_| true,
    );
    let _ = world.post_actor_tick(0.016);
    world.tick_end(0.016);
    if world.tick_counts() != (1, 1) {
        return Err("WorldManager tick_start/tick_end counts mismatch".to_string());
    }
    world.on_world_cleanup(true);
    if !world
        .component_pool
        .get_component(comp)
        .is_some_and(|c| c.is_destroyed())
    {
        return Err("WorldManager cleanup did not destroy pooled components".to_string());
    }
    Ok(())
}

/// Verify `UNiagaraDataInterfaceDataTable`, `UNiagaraDataInterfaceMemoryBuffer`, and `UNiagaraDataInterfaceRenderTargetVolume`.
fn test_data_table_memory_buffer_and_volume_rt() -> Result<(), String> {
    // 1. DataTable DI with row filtering
    let mut table = dt::UNiagaraDataTable::new("Weapons");
    let mut r0 = dt::FNiagaraDataTableRow::new("Sword");
    r0.set("Damage", dt::FNiagaraDataTableValue::Float(45.0));
    let mut r1 = dt::FNiagaraDataTableRow::new("Bow");
    r1.set("Damage", dt::FNiagaraDataTableValue::Float(30.0));
    r1.set("Ammo", dt::FNiagaraDataTableValue::Int(12));
    table.add_row(r0);
    table.add_row(r1);

    let di_dt = dt::UNiagaraDataInterfaceDataTable::new(table, vec!["Bow".to_string()]);
    if di_dt.get_num_rows() != 1
        || di_dt.read_float_by_index(0, "Damage") != (true, 30.0)
        || di_dt.read_int_by_index(0, "Ammo") != (true, 12)
        || di_dt.read_float_by_index(1, "Damage") != (false, 0.0)
        || di_dt.get_row_by_name("Sword").is_some()
    {
        return Err("DataTable DI filtering or typed lookup failed".to_string());
    }

    // 2. MemoryBuffer DI atomics, bounds checking, and SimCache round-trip
    let di_mem =
        mem_buf::UNiagaraDataInterfaceMemoryBuffer::new(4, mem_buf::ENiagaraGpuSyncMode::SyncBoth);
    let mut mem_inst = di_mem.init_per_instance_data();
    if !mem_inst.store_float(0, 3.25)
        || !mem_inst.store_int(1, 10)
        || mem_inst.store_int(4, 99)
        || mem_inst.load_float(0) != (true, 3.25)
        || mem_inst.atomic_add(1, 5) != (true, 10)
        || mem_inst.atomic_max(1, 20) != (true, 15)
        || mem_inst.atomic_cas(1, 20, 42) != (true, 20)
        || mem_inst.load_int(1) != (true, 42)
    {
        return Err("MemoryBuffer DI store/load/atomic operations failed".to_string());
    }
    let mut mem_cache = mem_buf::UNDIMemoryBufferSimCacheData::default();
    di_mem.sim_cache_write_frame(&mut mem_cache, 0, &mem_inst);
    mem_inst.clear();
    if mem_inst.load_int(1) != (true, 0)
        || !di_mem.sim_cache_read_frame(&mem_cache, 0, &mut mem_inst)
        || mem_inst.load_int(1) != (true, 42)
    {
        return Err("MemoryBuffer DI SimCache round-trip failed".to_string());
    }

    // 3. RenderTargetVolume DI voxel read/write, mip calculation, trilinear sampling, and snapshot
    let di_vol = rt_vol::UNiagaraDataInterfaceRenderTargetVolume::new(
        [2, 2, 2],
        rt_vol::ENiagaraVolumeFormat::RGBA16f,
    );
    let mut vol_inst = di_vol.init_per_instance_data();
    if vol_inst.mip_levels != 2 || vol_inst.memory_bytes() != 8 * 8 {
        return Err("RenderTargetVolume mip levels or memory accounting mismatch".to_string());
    }
    vol_inst.set_value(0, 0, 0, [0.0, 0.0, 0.0, 1.0]);
    vol_inst.set_value(1, 0, 0, [1.0, 0.0, 0.0, 1.0]);
    vol_inst.set_value(0, 1, 0, [0.0, 1.0, 0.0, 1.0]);
    vol_inst.set_value(1, 1, 0, [1.0, 1.0, 0.0, 1.0]);
    vol_inst.set_value(0, 0, 1, [0.0, 0.0, 1.0, 1.0]);
    vol_inst.set_value(1, 0, 1, [1.0, 0.0, 1.0, 1.0]);
    vol_inst.set_value(0, 1, 1, [0.0, 1.0, 1.0, 1.0]);
    vol_inst.set_value(1, 1, 1, [1.0, 1.0, 1.0, 1.0]);
    // Exact center (0.5, 0.5, 0.5) trilinearly blends all 8 corners -> (0.5, 0.5, 0.5, 1.0)
    let mid = vol_inst.sample_volume([0.5, 0.5, 0.5]);
    if (mid[0] - 0.5).abs() > 1e-4
        || (mid[1] - 0.5).abs() > 1e-4
        || (mid[2] - 0.5).abs() > 1e-4
        || (mid[3] - 1.0).abs() > 1e-4
    {
        return Err(format!(
            "RenderTargetVolume trilinear sample mismatch: {mid:?}"
        ));
    }
    let snap = vol_inst.snapshot();
    vol_inst.clear([0.0; 4]);
    if !vol_inst.restore([2, 2, 2], &snap) || vol_inst.get_value(1, 1, 1) != [1.0, 1.0, 1.0, 1.0] {
        return Err("RenderTargetVolume snapshot/restore failed".to_string());
    }
    Ok(())
}

/// Run all Batch 14 Niagara WorldManager, ScalabilityManager, DataTable, MemoryBuffer, and VolumeRT tests.
pub fn run() -> Result<(), String> {
    test_scalability_manager()?;
    test_world_manager()?;
    test_data_table_memory_buffer_and_volume_rt()?;
    niagara_gpu_counts_and_collision::run()?;
    Ok(())
}
