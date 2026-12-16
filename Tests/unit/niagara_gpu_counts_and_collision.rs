#[path = "niagara_mesh_grid_and_perf.rs"]
mod niagara_mesh_grid_and_perf;

use std::sync::Arc;

use niagara::UNiagaraSystem;
use niagara::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use niagara::dataset::FNiagaraDataSet;
use niagara::niagara_component_pool::{
    ENCPoolMethod, ENiagaraPoolWorldType, FNiagaraSystemTemplateId,
};
use niagara::niagara_effect_type as effect;
use niagara::niagara_function_library as func_lib;
use niagara::niagara_gpu_instance_count_manager as gpu_cnt;
use niagara::niagara_landscape::{FNDILandscapeHeightField, UNiagaraDataInterfaceLandscape};
use niagara::niagara_renderer_components::{
    FNiagaraRendererComponents, UNiagaraComponentRendererProperties,
};
use niagara::niagara_rigid_mesh_collision as rigid;
use niagara::niagara_world_manager::{FNiagaraCachedViewInfo, FNiagaraWorldManager};

/// Verify `FNiagaraGPUInstanceCountManager` allocation, deferred PreOpaque frees, draw-indirect dedup, and stereo scaling.
fn test_gpu_instance_count_manager() -> Result<(), String> {
    let mut mgr = gpu_cnt::FNiagaraGPUInstanceCountManager::new();
    let mut slot0 = mgr.acquire_entry();
    let slot1 = mgr.acquire_entry();
    if slot0 != 0 || slot1 != 1 {
        return Err("Expected sequential initial count buffer offsets".to_string());
    }
    mgr.add_instance_count_init_task(slot0, 128);
    mgr.add_instance_count_init_task(slot1, 64);
    mgr.process_init_instance_count_tasks();
    if mgr.get_count(slot0) != 128 || mgr.get_count(slot1) != 64 {
        return Err("Init instance count tasks did not write to count buffer".to_string());
    }

    // Deduplicated draw-indirect task + instanced stereo doubling
    let task_a = gpu_cnt::FNiagaraDrawIndirectArgGenTaskInfo::new(slot1, 6, 0, true, false);
    let indirect_a =
        mgr.add_draw_indirect(task_a, gpu_cnt::ENiagaraGpuComputeTickStage::PreInitViews);
    let indirect_dup =
        mgr.add_draw_indirect(task_a, gpu_cnt::ENiagaraGpuComputeTickStage::PreInitViews);
    if indirect_a != indirect_dup || !indirect_a.is_valid() {
        return Err("Draw indirect task deduplication failed".to_string());
    }

    // Deferred free of slot0 executes on PreOpaque update
    mgr.free_entry(&mut slot0);
    if slot0 != u32::MAX || !mgr.has_entries_pending_free() {
        return Err("free_entry must invalidate offset and queue clear task".to_string());
    }
    mgr.update_draw_indirect_buffers(gpu_cnt::ENiagaraGPUCountUpdatePhase::PreOpaque);
    let args = mgr
        .get_draw_indirect_args(indirect_a)
        .ok_or_else(|| "Missing generated draw indirect args".to_string())?;
    if args.index_count_per_instance != 6
        || args.instance_count != 128 // 64 * 2 for instanced stereo
        || mgr.get_count(0) != 0
        || mgr.free_entry_count() != 1
    {
        return Err(format!(
            "Draw indirect args or deferred clear mismatch: {args:?}"
        ));
    }
    if mgr.acquire_entry() != 0 {
        return Err("Freed slot 0 was not recycled on next acquire_entry".to_string());
    }
    mgr.copy_to_multi_view_count_buffer();
    if mgr.multi_view_counts().get(slot1 as usize) != Some(&64) {
        return Err("Multi-view count buffer copy mismatch".to_string());
    }
    mgr.update_draw_indirect_buffers(gpu_cnt::ENiagaraGPUCountUpdatePhase::PostOpaque);
    Ok(())
}

/// Verify `UNiagaraFunctionLibrary` pre-cull spawning, pooling, and HWRT collision group allocator.
fn test_function_library() -> Result<(), String> {
    let mut world = FNiagaraWorldManager::new(ENiagaraPoolWorldType::Game);
    world.set_cached_views(vec![FNiagaraCachedViewInfo {
        view_origin: [0.0, 0.0, 0.0],
        view_forward: [1.0, 0.0, 0.0],
        max_view_distance: 500.0,
    }]);

    let settings = effect::FNiagaraSystemScalabilitySettings {
        b_active_on_platform: true,
        b_cull_by_distance: true,
        max_distance: 100.0,
        ..Default::default()
    };
    let mut sys = UNiagaraSystem::default();
    sys.effect_type = Some(effect::UNiagaraEffectType {
        system_scalability_settings: vec![settings],
        ..Default::default()
    });

    let far_params = func_lib::FFXSystemSpawnParameters {
        template_id: FNiagaraSystemTemplateId(11),
        effect_type_id: 1,
        location: [250.0, 0.0, 0.0],
        pooling_method: ENCPoolMethod::AutoRelease,
        b_pre_cull_check: true,
        ..Default::default()
    };
    if func_lib::UNiagaraFunctionLibrary::spawn_system_at_location(&mut world, &sys, &far_params)
        .is_some()
    {
        return Err("Expected distant spawn to be pre-culled".to_string());
    }

    let near_params = func_lib::FFXSystemSpawnParameters {
        location: [25.0, 0.0, 0.0],
        scale: [2.0, 2.0, 2.0],
        ..far_params
    };
    let handle = func_lib::UNiagaraFunctionLibrary::spawn_system_attached(
        &mut world,
        &sys,
        77,
        &near_params,
    )
    .ok_or_else(|| "Near spawn unexpectedly culled".to_string())?;
    let comp = world
        .component_pool
        .get_component(handle)
        .ok_or_else(|| "Spawned component missing".to_string())?;
    if comp.attach_parent != Some(77) || comp.relative_scale_3d != [2.0, 2.0, 2.0] || !comp.b_active
    {
        return Err("SpawnSystemAttached component state mismatch".to_string());
    }

    let mut groups = func_lib::FNiagaraRayTracedCollisionGroupAllocator::new(2);
    let g0 = groups.acquire();
    let g1 = groups.acquire();
    let g_full = groups.acquire();
    if g0 != 0 || g1 != 1 || g_full != -1 || !groups.release(g0) || groups.acquire() != 0 {
        return Err("HWRT collision group acquire/release recycling failed".to_string());
    }
    Ok(())
}

/// Verify `UNiagaraDataInterfaceLandscape`, `UNiagaraDataInterfaceRigidMeshCollisionQuery`, and `FNiagaraRendererComponents`.
fn test_landscape_rigid_collision_and_component_renderer() -> Result<(), String> {
    // 1. Landscape inclined plane z = 0.5 * x -> bilinear height & exact surface normal
    let mut heights = Vec::with_capacity(9);
    for _y in 0..3 {
        for x in 0..3 {
            heights.push((x as f32) * 5.0); // quad_size = 10 -> slope dz/dx = 0.5
        }
    }
    let mut hf = FNDILandscapeHeightField::new(3, 3, [0.0, 0.0], [10.0, 10.0], heights);
    hf.physical_material_indices[4] = 3;
    let landscape = UNiagaraDataInterfaceLandscape::new(hf);
    let (ok_h, h_val) = landscape.get_height(5.0, 5.0);
    let (ok_n, n_val) = landscape.get_world_normal(10.0, 10.0);
    let (ok_pm, pm_idx) = landscape.get_physical_material_index(10.0, 10.0);
    let expected_inv = (0.25f32 + 1.0).sqrt().recip();
    if !ok_h
        || (h_val - 2.5).abs() > 1e-4
        || !ok_n
        || (n_val[0] - (-0.5 * expected_inv)).abs() > 1e-4
        || (n_val[2] - expected_inv).abs() > 1e-4
        || !ok_pm
        || pm_idx != 3
    {
        return Err("Landscape DI height/normal/physmat query mismatch".to_string());
    }

    // 2. RigidMeshCollisionQuery SDF, velocity, mobility & tag filtering
    let mut di_rigid = rigid::UNiagaraDataInterfaceRigidMeshCollisionQuery {
        actor_tags: vec!["Collider".to_string()],
        b_only_use_moveable: true,
        ..Default::default()
    };
    di_rigid.collect_primitives(&[
        rigid::FRigidCollisionPrimitive {
            component_id: 1,
            actor_tag: "Collider".to_string(),
            component_tag: String::new(),
            b_movable: false, // filtered out by b_only_use_moveable
            shape: rigid::ERigidCollisionShape::Sphere { radius: 2.0 },
            current_center: [0.0, 0.0, 0.0],
            previous_center: [0.0, 0.0, 0.0],
        },
        rigid::FRigidCollisionPrimitive {
            component_id: 2,
            actor_tag: "Collider".to_string(),
            component_tag: String::new(),
            b_movable: true,
            shape: rigid::ERigidCollisionShape::Box {
                half_extents: [1.0, 1.0, 1.0],
            },
            current_center: [10.0, 0.0, 0.0],
            previous_center: [9.0, 0.0, 0.0],
        },
    ]);
    if di_rigid.arrays.element_offsets.num_elements != 1 {
        return Err("RigidMesh mobility filtering failed".to_string());
    }
    let hit = di_rigid.query_closest_point([13.0, 0.0, 0.0], 0.5);
    if !hit.b_hit
        || hit.component_id != 2
        || (hit.signed_distance - 2.0).abs() > 1e-4
        || (hit.closest_point[0] - 11.0).abs() > 1e-4
        || (hit.closest_normal[0] - 1.0).abs() > 1e-4
        || (hit.closest_velocity[0] - 2.0).abs() > 1e-4
    {
        return Err(format!("RigidMesh SDF/velocity query mismatch: {hit:?}"));
    }

    // 3. ComponentRenderer persistent ID assignment, count limit, and recycling on particle death
    let mut compiled = FNiagaraDataSetCompiledData::default();
    compiled.variables.push(FNiagaraVariableBase {
        name: "Position".to_string(),
        type_name: "FVector3f".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 3,
            int32_components: 0,
            half_components: 0,
        },
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "UniqueID".to_string(),
        type_name: "Int32".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 1,
            half_components: 0,
        },
    });
    compiled.build_layout();
    let compiled_arc = Arc::new(compiled);

    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(Arc::clone(&compiled_arc)), 3);
    populate_ids_and_x(&mut ds, &[10, 20, 30], &[1.0, 2.0, 3.0])?;

    let mut props = UNiagaraComponentRendererProperties {
        component_count_limit: 2,
        ..Default::default()
    };
    props.cache_from_compiled_data(Some(&compiled_arc));

    let mut comp_renderer = FNiagaraRendererComponents::new();
    comp_renderer.update_from_dataset(&props, &ds);
    if comp_renderer.active_component_count() != 2 || comp_renderer.components().len() != 2 {
        return Err("ComponentRenderer failed to enforce component_count_limit".to_string());
    }
    let id_for_20 = comp_renderer
        .components()
        .iter()
        .find(|c| c.assigned_particle_id == Some(20))
        .map(|c| c.component_id)
        .ok_or_else(|| "Particle 20 missing component assignment".to_string())?;

    // Frame 2: particle 10 dies, particle 20 stays alive at index 0 -> keeps same component_id & activation_count == 1
    populate_ids_and_x(&mut ds, &[20], &[5.0])?;
    comp_renderer.update_from_dataset(&props, &ds);
    let kept = comp_renderer
        .components()
        .iter()
        .find(|c| c.assigned_particle_id == Some(20))
        .ok_or_else(|| "Particle 20 lost its persistent component".to_string())?;
    if comp_renderer.active_component_count() != 1
        || kept.component_id != id_for_20
        || kept.activation_count != 1
        || (kept.location[0] - 5.0).abs() > 1e-4
    {
        return Err(format!(
            "ComponentRenderer persistent ID tracking failed: active={} id={} expected={} act_cnt={} loc={:?}",
            comp_renderer.active_component_count(),
            kept.component_id,
            id_for_20,
            kept.activation_count,
            kept.location
        ));
    }
    Ok(())
}

/// Populate test dataset with `UniqueID` and X positions.
fn populate_ids_and_x(ds: &mut FNiagaraDataSet, ids: &[i32], xs: &[f32]) -> Result<(), String> {
    ds.begin_simulate(false)?;
    ds.allocate(ids.len() as i32, false)?;
    if let Some(dst) = ds.get_destination_data_mut() {
        dst.set_num_instances(ids.len() as u32);
        if let Some(px) = dst.get_float_component_mut(0) {
            for (slot, &x) in px.iter_mut().zip(xs.iter()) {
                *slot = x.to_bits();
            }
        }
        if let Some(uid) = dst.get_int32_component_mut(0) {
            for (slot, &id) in uid.iter_mut().zip(ids.iter()) {
                *slot = id as u32;
            }
        }
    }
    ds.end_simulate(true)
}

/// Run all Batch 15 Niagara GPUInstanceCountManager, FunctionLibrary, Landscape, RigidMeshCollision, and ComponentRenderer tests.
pub fn run() -> Result<(), String> {
    test_gpu_instance_count_manager()?;
    test_function_library()?;
    test_landscape_rigid_collision_and_component_renderer()?;
    niagara_mesh_grid_and_perf::run()?;
    Ok(())
}
