#[path = "niagara_ndc_handler_simcache_dbg_moviescene_uvqt_accessor.rs"]
mod niagara_ndc_handler_simcache_dbg_moviescene_uvqt_accessor;
use std::collections::BTreeMap;

use niagara::compiled_data::FNiagaraVariableBase;
use niagara::niagara_compute_execution_context::FNiagaraComputeExecutionContext;
use niagara::niagara_data_interface_array_mesh as array_mesh;
use niagara::niagara_data_interface_material_instance_dynamic as mid_di;
use niagara::niagara_data_interface_material_parameter_collection as mpc_di;
use niagara::niagara_data_interface_rw::INDEX_NONE_U32;
use niagara::niagara_simulation_task_priority as task_pri;
use niagara::niagara_system_gpu_compute_proxy as gpu_proxy;

/// Execute unit tests for MID DI, MPC DI, SimulationTaskPriority, ArrayMesh DI, and GpuComputeProxy.
pub fn run() -> Result<(), String> {
    test_mid_data_interface()?;
    test_mpc_data_interface()?;
    test_simulation_task_priority()?;
    test_array_mesh_data_interface()?;
    test_system_gpu_compute_proxy()?;
    niagara_ndc_handler_simcache_dbg_moviescene_uvqt_accessor::run()?;
    Ok(())
}

/// Verify MID DI parameter resolution, CPU-only target, function descriptors, and command flush.
fn test_mid_data_interface() -> Result<(), String> {
    let mut di = mid_di::UNiagaraDataInterfaceMaterialInstanceDynamic::new(Some(10));
    di.instanced_material_param_binding.resolved_parameter = FNiagaraVariableBase {
        name: "User.TargetMID".to_string(),
        type_name: "UObject".to_string(),
        ..Default::default()
    };
    if !di.can_execute_on_target(false) || di.can_execute_on_target(true) {
        return Err("MID DI target support mismatch".to_string());
    }
    let funcs = di.get_functions();
    if funcs.len() != 2
        || funcs[0].name != mid_di::SET_SCALAR_PARAMETER_FUNC_NAME
        || funcs[1].name != mid_di::SET_VECTOR4_PARAMETER_FUNC_NAME
    {
        return Err("MID DI function descriptors mismatch".to_string());
    }
    let mut params = BTreeMap::new();
    let mut inst = di.init_per_instance_data(&params);
    if inst.resolved_material_id != Some(10) {
        return Err("MID DI default resolution failed".to_string());
    }
    params.insert("User.TargetMID".to_string(), Some(42));
    di.per_instance_tick(&mut inst, &params);
    if inst.resolved_material_id != Some(42) {
        return Err("MID DI bound resolution failed".to_string());
    }
    inst.vm_set_scalar_parameter("EmissiveBoost", 3.5);
    inst.vm_set_vector4_parameter("Tint", [1.0, 0.5, 0.25, 1.0]);
    let mut materials = BTreeMap::new();
    materials.insert(42, mid_di::FMaterialInstanceDynamicState::new(42));
    if inst.flush_commands_to_materials(&mut materials) != 2 {
        return Err("MID DI command flush count mismatch".to_string());
    }
    let mid = &materials[&42];
    if mid.scalar_params.get("EmissiveBoost") != Some(&3.5)
        || mid.vector_params.get("Tint") != Some(&[1.0, 0.5, 0.25, 1.0])
    {
        return Err("MID DI parameter flush values mismatch".to_string());
    }
    Ok(())
}

/// Verify MPC DI default asset lookup, bound collection asset override, and direct instance binding.
fn test_mpc_data_interface() -> Result<(), String> {
    let mut di = mpc_di::UNiagaraDataInterfaceMaterialParameterCollection::new(Some(100));
    di.collection_binding.resolved_parameter = FNiagaraVariableBase {
        name: "User.MPC".to_string(),
        type_name: "UObject".to_string(),
        ..Default::default()
    };
    let mut world_map = BTreeMap::new();
    world_map.insert(100, 500);
    world_map.insert(200, 600);
    let mut obj_params = BTreeMap::new();
    let mut inst = di.init_per_instance_data(&obj_params, &world_map);
    if inst.resolved_mpc_instance_id != Some(500) {
        return Err("MPC DI default world lookup failed".to_string());
    }
    obj_params.insert(
        "User.MPC".to_string(),
        mpc_di::FMpcBoundObject::CollectionAsset(200),
    );
    di.per_instance_tick(&mut inst, &obj_params, &world_map);
    if inst.resolved_mpc_instance_id != Some(600) {
        return Err("MPC DI asset override lookup failed".to_string());
    }
    obj_params.insert(
        "User.MPC".to_string(),
        mpc_di::FMpcBoundObject::Instance(777),
    );
    di.per_instance_tick(&mut inst, &obj_params, &world_map);
    if inst.resolved_mpc_instance_id != Some(777) {
        return Err("MPC DI direct instance binding failed".to_string());
    }
    inst.vm_set_scalar_parameter("WindSpeed", 12.0);
    inst.vm_set_vector4_parameter("WindDir", [0.0, 1.0, 0.0, 1.0]);
    let mut instances = BTreeMap::new();
    instances.insert(
        777,
        mpc_di::FMaterialParameterCollectionInstanceState::new(777, 200),
    );
    if inst.flush_commands_to_world(&mut instances) != 2
        || instances[&777].scalar_params.get("WindSpeed") != Some(&12.0)
    {
        return Err("MPC DI flush mismatch".to_string());
    }
    Ok(())
}

/// Verify NiagaraSimulationTaskPriority CVar parsing, non-overlapping clamping, and presets.
fn test_simulation_task_priority() -> Result<(), String> {
    let mut cfg = task_pri::FNiagaraSimulationTaskPriorityConfig::default();
    cfg.update_tick_group_priorities("TG_PrePhysics:2,TG_PostUpdateWork:3,Invalid:99");
    if !cfg.initialized
        || cfg
            .get_tick_group_priority(task_pri::ENiagaraTickingGroup::PrePhysics, true, false)
            .thread_priority
            != task_pri::ETaskThreadPriority::Normal
        || cfg
            .get_tick_group_priority(task_pri::ENiagaraTickingGroup::PostUpdateWork, true, false)
            .thread_priority
            != task_pri::ETaskThreadPriority::Background
    {
        return Err("Task priority CVar parse mismatch".to_string());
    }
    let non_overlap =
        cfg.get_tick_group_priority(task_pri::ENiagaraTickingGroup::PostUpdateWork, false, false);
    if non_overlap.thread_priority != task_pri::ETaskThreadPriority::High
        || non_overlap.task_priority != task_pri::ETaskPriorityLevel::Normal
    {
        return Err("Non-overlapping task priority mismatch".to_string());
    }
    cfg.apply_test_preset(3);
    if cfg.get_post_actor_tick_priority().task_priority != task_pri::ETaskPriorityLevel::High
        || cfg.dump_priorities().len() != 10
    {
        return Err("Task priority preset/dump mismatch".to_string());
    }
    Ok(())
}

/// Verify ArrayMesh DI reimport notifications, static mesh conversion, and per-instance overrides.
fn test_array_mesh_data_interface() -> Result<(), String> {
    let mesh_a = array_mesh::FNiagaraMeshRendererMeshPropertiesBase {
        mesh_asset_path: "/Game/Meshes/Cube".to_string(),
        scale: [2.0, 2.0, 2.0],
        rotation_deg: [0.0, 90.0, 0.0],
        pivot_offset: [0.0, 0.0, 5.0],
        pivot_offset_space: array_mesh::ENiagaraArrayMeshPivotOffsetSpace::Local,
    };
    let mut di = array_mesh::UNiagaraDataInterfaceArrayMesh::new(vec![mesh_a.clone()]);
    if array_mesh::FNdiArrayMeshHelper::SUPPORTS_CPU
        || array_mesh::FNdiArrayMeshHelper::SUPPORTS_GPU
        || !di.on_asset_reimported("/Game/Meshes/Cube")
        || di.on_asset_reimported("/Game/Meshes/Other")
        || di.render_state_recreate_count != 1
    {
        return Err("ArrayMesh DI reimport behavior mismatch".to_string());
    }
    di.set_niagara_array_mesh_sm(
        Some(99),
        &[
            "/Game/Meshes/Sphere".to_string(),
            "/Game/Meshes/Cone".to_string(),
        ],
    );
    let mut seen_count = 0usize;
    let mut names = String::new();
    di.for_each_mesh(
        Some(99),
        |n| seen_count = n,
        |entry| {
            array_mesh::FNdiArrayMeshHelper::append_value_to_string(entry, &mut names);
            names.push(';');
        },
    );
    if seen_count != 2
        || names != "/Game/Meshes/Sphere;/Game/Meshes/Cone;"
        || !mesh_a.is_nearly_equal(&mesh_a, 1e-4)
    {
        return Err("ArrayMesh DI ForEachMesh mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraSystemGpuComputeProxy tick stage selection, DI packet consumption, and cleanup.
fn test_system_gpu_compute_proxy() -> Result<(), String> {
    let req_early = gpu_proxy::FNiagaraGpuProxyRequirements {
        requires_early_view_data: true,
        ..Default::default()
    };
    let mut proxy = gpu_proxy::FNiagaraSystemGpuComputeProxy::new(
        55,
        [1.0, 2.0, 3.0],
        req_early,
        vec![(FNiagaraComputeExecutionContext::default(), 4)],
        &[2, 3],
        false,
    );
    if proxy.compute_tick_stage != gpu_proxy::ENiagaraGpuComputeTickStage::PostInitViews
        || proxy.gpu_count_buffer_estimate != 9
        || !proxy.uses_dummy_static_float_buffer
    {
        return Err("GpuComputeProxy initialization mismatch".to_string());
    }
    proxy.add_to_render_thread();
    if !proxy.registered_with_dispatch || !proxy.compute_contexts[0].data_buffers_rt[0].allocated {
        return Err("GpuComputeProxy AddToRenderThread mismatch".to_string());
    }
    if proxy.queue_tick(gpu_proxy::FNiagaraQueuedGpuSystemTick::default()) {
        return Err("GpuComputeProxy accepted invalid tick".to_string());
    }
    let valid = gpu_proxy::FNiagaraQueuedGpuSystemTick {
        system_instance_id: 55,
        valid: true,
        di_instance_blob: vec![1, 2, 3, 4, 5, 6],
        di_entries: vec![gpu_proxy::FNiagaraGpuTickDiEntry {
            proxy_id: 901,
            byte_offset: 2,
            byte_len: 3,
        }],
    };
    if !proxy.queue_tick(valid)
        || proxy.consumed_di_packets.len() != 1
        || proxy.consumed_di_packets[0].payload != vec![3, 4, 5]
    {
        return Err("GpuComputeProxy QueueTick DI consumption mismatch".to_string());
    }
    proxy.compute_contexts[0].data_buffers_rt[0].gpu_instance_count_offset = 17;
    if proxy.release_ticks(1, false) != 1
        || proxy.compute_contexts[0].data_buffers_rt[0].gpu_instance_count_offset != 17
    {
        return Err("GpuComputeProxy multi-view ReleaseTicks mismatch".to_string());
    }
    proxy.remove_from_render_thread();
    if proxy.registered_with_dispatch
        || proxy.compute_contexts[0].data_buffers_rt[0].allocated
        || proxy.compute_contexts[0].data_buffers_rt[0].gpu_instance_count_offset != INDEX_NONE_U32
    {
        return Err("GpuComputeProxy RemoveFromRenderThread mismatch".to_string());
    }
    Ok(())
}
