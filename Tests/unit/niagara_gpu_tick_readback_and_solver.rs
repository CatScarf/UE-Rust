#[path = "niagara_ndc_accessors_and_volumes.rs"]
mod niagara_ndc_accessors_and_volumes;
use niagara::compiled_data::FNiagaraDataSetCompiledData;
use niagara::dataset::FNiagaraDataSet;
use niagara::niagara_async_gpu_trace_helper::FNiagaraAsyncGpuTraceHelper;
use niagara::niagara_data_interface_async_gpu_trace::{
    ENDICollisionQueryAsyncGpuTraceProvider, FNiagaraAsyncGpuTraceResult,
};
use niagara::niagara_data_set_readback::{
    FNiagaraDataBufferReadback, FNiagaraDataSetReadback, FNiagaraGpuReadbackSource,
};
use niagara::niagara_gpu_instance_count_manager::FNiagaraGPUInstanceCountManager;
use niagara::niagara_gpu_system_tick as gpu_tick;
use niagara::niagara_script_execution_parameter_store as exec_store;
use niagara::niagara_stateless_module_solve_velocities_and_forces as stateless_solver;
use niagara::simulation_stage_compile_data::{
    ENiagaraGpuDispatchType, ENiagaraIterationSource, ENiagaraSimStageExecuteBehavior,
};
use std::sync::Arc;

/// Execute unit tests for GPU system tick, async trace helper, dataset readback, exec param store, and stateless solver.
pub fn run() -> Result<(), String> {
    test_gpu_system_tick()?;
    test_async_gpu_trace_helper()?;
    test_dataset_readback()?;
    test_script_execution_parameter_store()?;
    test_stateless_solve_velocities_and_forces()?;
    niagara_ndc_accessors_and_volumes::run()?;
    Ok(())
}

/// Verify GPU tick packing, overlap group propagation across CPU emitters, direct dispatch, and UBs.
fn test_gpu_system_tick() -> Result<(), String> {
    let mut tick = gpu_tick::FNiagaraGPUSystemTick::default();
    tick.pack_di_instance_data(&[(101, &[1u8; 5]), (202, &[2u8; 16])]);
    let di_data = tick
        .di_instance_data
        .as_ref()
        .ok_or_else(|| "Missing packed DI data".to_string())?;
    if di_data.interface_proxies_to_offsets.get(&101) != Some(&0)
        || di_data.interface_proxies_to_offsets.get(&202) != Some(&16)
    {
        return Err(format!(
            "Unexpected DI alignment offsets: {:?}",
            di_data.interface_proxies_to_offsets
        ));
    }

    let mut params = gpu_tick::FNiagaraGpuStageParamValues::default();
    params.int_params.insert("GridX".to_string(), 8);
    params.int_params.insert("GridY".to_string(), 4);
    params.bool_params.insert("RunStage1".to_string(), false);

    let cpu_barrier = gpu_tick::FNiagaraGpuEmitterTickInput {
        emitter_index: 0,
        is_gpu_sim: false,
        has_ticked: true,
        start_new_overlap_group: true,
        ..Default::default()
    };
    let gpu_emitter = gpu_tick::FNiagaraGpuEmitterTickInput {
        emitter_index: 1,
        is_gpu_sim: true,
        has_ticked: true,
        has_interpolation_parameters: true,
        reset_pending: true,
        particle_count_read_fence: 5,
        emitter_param_curr: vec![1, 2, 3, 4],
        emitter_param_prev: vec![5, 6, 7, 8],
        external_param_curr: vec![10, 11, 12, 13],
        external_param_prev: vec![20, 21, 22, 23],
        external_cbuffer_used: [true, true],
        data_interface_proxies: vec![Some(55)],
        execution_loops: vec![gpu_tick::FNiagaraSimStageExecutionLoopData {
            num_loops_binding: String::new(),
            num_loops: 2,
            start_stage_index: 0,
            end_stage_index: 1,
        }],
        sim_stage_meta_data: vec![
            gpu_tick::FSimulationStageMetaData {
                execute_behavior: ENiagaraSimStageExecuteBehavior::OnSimulationReset,
                num_iterations: 3,
                iteration_source_type: ENiagaraIterationSource::DirectSet,
                gpu_dispatch_type: ENiagaraGpuDispatchType::TwoD,
                element_count_x_binding: "GridX".to_string(),
                element_count_y_binding: "GridY".to_string(),
                output_di_proxies: vec![55],
                ..Default::default()
            },
            gpu_tick::FSimulationStageMetaData {
                enabled_binding: "RunStage1".to_string(),
                num_iterations: 2,
                ..Default::default()
            },
        ],
        bound_params: params,
        ..Default::default()
    };

    let mut inputs = vec![cpu_barrier, gpu_emitter];
    tick.init(77, (&[1], &[2]), (&[3], &[4]), (&[5], &[6]), &mut inputs);
    if !tick.is_valid() || tick.instances.len() != 1 || tick.total_dispatches != 6 {
        return Err(format!(
            "Unexpected GPU tick state: valid={} count={} dispatches={}",
            tick.is_valid(),
            tick.instances.len(),
            tick.total_dispatches
        ));
    }
    let inst = &tick.instances[0];
    if !inst.b_start_new_overlap_group
        || !inst.b_reset_data
        || inst.particle_count_fence != 6
        || inst.per_stage_info.len() != 2
        || inst.per_stage_info[0].element_count_xyz != [8, 4, 1]
    {
        return Err(format!("Unexpected compute instance state: {inst:?}"));
    }
    tick.build_uniform_buffers();
    let curr_ub = tick
        .get_external_uniform_buffer(0, false)
        .ok_or_else(|| "Missing current UB".to_string())?;
    let prev_ub = tick
        .get_external_uniform_buffer(0, true)
        .ok_or_else(|| "Missing previous UB".to_string())?;
    if curr_ub.bytes != vec![10, 11, 12, 13] || prev_ub.bytes != vec![20, 21, 22, 23] {
        return Err("External uniform buffer payload mismatch".to_string());
    }
    let fences = tick.destroy();
    if fences != vec![(1, 6)] {
        return Err(format!("Unexpected destroy fences: {fences:?}"));
    }
    Ok(())
}

/// Verify AsyncGpuTraceHelper multi-frame scratch chaining, TLAS fallback, and collision group pool.
fn test_async_gpu_trace_helper() -> Result<(), String> {
    let mut helper = FNiagaraAsyncGpuTraceHelper::default();
    let g0 = helper.acquire_gpu_ray_traced_collision_group();
    let g1 = helper.acquire_gpu_ray_traced_collision_group();
    helper.release_gpu_ray_traced_collision_group(g0);
    let g2 = helper.acquire_gpu_ray_traced_collision_group();
    if g0 != 0 || g1 != 1 || g2 != 0 {
        return Err(format!("Collision group pool mismatch: {g0}, {g1}, {g2}"));
    }
    helper.set_primitive_collision_group(999, 1);
    helper.post_render_opaque();
    if helper.b_collision_group_map_dirty || helper.collision_group_rebuild_count != 1 {
        return Err("Collision group hash map did not rebuild".to_string());
    }

    // Frame 1 without TLAS should fall back from HWRT to GSDF.
    helper.begin_frame();
    helper.add_to_dispatch(50, 4, 1, ENDICollisionQueryAsyncGpuTraceProvider::Default);
    helper.build_dispatch(50);
    helper.build_dummy_dispatch();
    let mut used_provider = ENDICollisionQueryAsyncGpuTraceProvider::None;
    let issued = helper.end_frame(false, |prov, _req| {
        used_provider = prov;
        Some(FNiagaraAsyncGpuTraceResult {
            hit_distance: 3.5,
            b_valid: true,
            ..Default::default()
        })
    });
    if issued != 1 || used_provider != ENDICollisionQueryAsyncGpuTraceProvider::GSDF {
        return Err(format!(
            "Expected GSDF fallback without TLAS, got {used_provider:?}"
        ));
    }

    // Frame 2 links last_frame_trace_results from frame 1.
    helper.begin_frame();
    helper.add_to_dispatch(50, 2, 0, ENDICollisionQueryAsyncGpuTraceProvider::Default);
    helper.build_dispatch(50);
    let d2 = helper
        .get_dispatch(50)
        .ok_or_else(|| "Missing frame 2 dispatch".to_string())?;
    if d2.last_frame_trace_results.count != 4 {
        return Err(format!(
            "Expected previous frame result count 4, got {}",
            d2.last_frame_trace_results.count
        ));
    }
    Ok(())
}

/// Verify CPU and GPU dataset readback wired to FNiagaraDataSet and FNiagaraGPUInstanceCountManager.
fn test_dataset_readback() -> Result<(), String> {
    let mut compiled = FNiagaraDataSetCompiledData::new();
    compiled.total_float_components = 2;
    compiled.total_int32_components = 1;
    compiled.total_half_components = 0;
    let compiled = Arc::new(compiled);

    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(compiled.clone()), 2);
    {
        let buf = ds.begin_simulate(true)?;
        buf.allocate(2, false);
        if let Some(c0) = buf.get_float_component_mut(0) {
            c0[0] = 1.5f32.to_bits();
        }
        if let Some(c1) = buf.get_float_component_mut(1) {
            c1[1] = 9.25f32.to_bits();
        }
        if let Some(ci) = buf.get_int32_component_mut(0) {
            ci[1] = 42;
        }
        buf.set_num_instances(2);
    }
    ds.end_simulate(true)?;

    let mut readback = FNiagaraDataSetReadback::default();
    readback.enqueue_cpu_readback("SparkCPU", &ds)?;
    if !readback.is_ready() || readback.get_source_name() != "SparkCPU" {
        return Err("CPU readback state invalid".to_string());
    }
    let out_buf = readback
        .get_data_set()
        .and_then(FNiagaraDataSet::get_current_data)
        .ok_or_else(|| "Missing readback dataset buffer".to_string())?;
    let f11 = out_buf
        .get_float_component(1)
        .and_then(|c| c.get(1))
        .map(|&w| f32::from_bits(w))
        .unwrap_or(0.0);
    if out_buf.get_num_instances() != 2 || (f11 - 9.25).abs() > 1.0e-5 {
        return Err(format!("CPU readback payload mismatch: f11={f11}"));
    }

    let mut count_mgr = FNiagaraGPUInstanceCountManager::new();
    let offset = count_mgr.acquire_entry();
    count_mgr.set_count(offset, 2);
    let gpu_src = FNiagaraGpuReadbackSource {
        count_offset: offset,
        float_data: vec![10.0, 20.0, 30.0, 40.0],
        int32_data: vec![7, 8],
        half_data: Vec::new(),
        id_to_index_table: vec![0, 1],
        float_stride: 2,
        int32_stride: 2,
        half_stride: 0,
        num_float_components: 2,
        num_int32_components: 1,
        num_half_components: 0,
        num_instances_allocated: 4,
    };
    let gpu_count = readback.enqueue_gpu_readback("SparkGPU", &ds, &gpu_src, &count_mgr)?;
    if gpu_count != 2 || readback.get_id_table() != [0, 1] {
        return Err("GPU dataset readback mismatch".to_string());
    }

    let mut buf_rb = FNiagaraDataBufferReadback::default();
    let gathered = buf_rb.enqueue_gpu_readback(&gpu_src, &count_mgr);
    if gathered != 2 {
        return Err("DataBufferReadback gather count mismatch".to_string());
    }
    let mut dst_ds = FNiagaraDataSet::new();
    dst_ds.init(Some(compiled), 2);
    {
        let dst_buf = dst_ds.begin_simulate(true)?;
        buf_rb.read_results_to_data_buffer(dst_buf)?;
        let out_f = dst_buf
            .get_float_component(1)
            .and_then(|c| c.get(1))
            .map(|&w| f32::from_bits(w))
            .unwrap_or(0.0);
        let out_i = dst_buf
            .get_int32_component(0)
            .and_then(|c| c.get(1))
            .map(|&w| w as i32)
            .unwrap_or(0);
        if (out_f - 40.0).abs() > 1.0e-5 || out_i != 8 {
            return Err("DataBufferReadback copy mismatch".to_string());
        }
    }
    dst_ds.end_simulate(true)?;
    Ok(())
}

/// Verify 16-byte HLSL OffsetAlign padding and interpolated CopyCurrToPrev in execution parameter stores.
fn test_script_execution_parameter_store() -> Result<(), String> {
    if exec_store::offset_align(4, 16) != 16 || exec_store::offset_align(4, 8) != 4 {
        return Err("OffsetAlign rule mismatch".to_string());
    }
    let mut store = exec_store::FNiagaraScriptExecutionParameterStore::default();
    let mut p0_bytes = Vec::new();
    p0_bytes.extend_from_slice(&3.5f32.to_le_bytes());
    let mut p1_bytes = Vec::new();
    for v in [1.0f32, 2.0, 3.0] {
        p1_bytes.extend_from_slice(&v.to_le_bytes());
    }
    store.init_from_owning_script(
        "ParticleSpawn",
        &[
            (
                "Rate".to_string(),
                exec_store::EExecutionParamType::Float,
                p0_bytes,
            ),
            (
                "Wind".to_string(),
                exec_store::EExecutionParamType::Vec3,
                p1_bytes,
            ),
        ],
        true,
        false,
        &[0xDE, 0xAD],
        &[10],
        &[20],
    );
    if store.parameter_size != 16 || store.parameter_data.len() != 32 {
        return Err(format!(
            "Expected 16/32 interpolated sizes, got {}/{}",
            store.parameter_size,
            store.parameter_data.len()
        ));
    }
    if store.padding_info.len() != 2
        || store.padding_info[0].dest_offset != 0
        || store.padding_info[1].dest_offset != 16
        || store.padded_parameter_size != 32
    {
        return Err(format!(
            "Unexpected GPU padding layout: {:?}",
            store.padding_info
        ));
    }
    let padded = store.copy_to_padded_buffer(&store.parameter_data);
    let rate = f32::from_le_bytes([padded[0], padded[1], padded[2], padded[3]]);
    let wind_z = f32::from_le_bytes([padded[24], padded[25], padded[26], padded[27]]);
    if (rate - 3.5).abs() > 1.0e-5 || (wind_z - 3.0).abs() > 1.0e-5 {
        return Err(format!(
            "Padded uniform buffer unpack mismatch: rate={rate}, wind_z={wind_z}"
        ));
    }

    let shared = Arc::new(store);
    let mut inst = exec_store::FNiagaraScriptInstanceParameterStore::default();
    inst.init_from_owning_context("ParticleSpawn", Some(shared));
    inst.parameter_data[0..4].copy_from_slice(&9.0f32.to_le_bytes());
    if !inst.copy_curr_to_prev() {
        return Err("CopyCurrToPrev failed".to_string());
    }
    let prev_rate = f32::from_le_bytes([
        inst.parameter_data[16],
        inst.parameter_data[17],
        inst.parameter_data[18],
        inst.parameter_data[19],
    ]);
    if (prev_rate - 9.0).abs() > 1.0e-5 || inst.get_script_literals() != [0xDE, 0xAD] {
        return Err(format!("CopyCurrToPrev mismatch: prev_rate={prev_rate}"));
    }
    Ok(())
}

/// Verify analytical drag integration, Newtonian motion, cone/point velocity, and global noise LUT.
fn test_stateless_solve_velocities_and_forces() -> Result<(), String> {
    // Newtonian motion without drag: v*t + 0.5*a*t^2
    let p_no_drag = stateless_solver::integrate_position(
        2.0,
        0.0,
        [10.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [0.0, 0.0, -10.0],
    );
    if (p_no_drag[0] - 24.0).abs() > 1.0e-4 || (p_no_drag[2] + 20.0).abs() > 1.0e-4 {
        return Err(format!("Newtonian integration mismatch: {p_no_drag:?}"));
    }
    // Exponential drag approaches terminal velocity = a / drag + wind
    let p_drag = stateless_solver::integrate_position(
        1.0,
        2.0,
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [0.0, 0.0, -20.0],
    );
    let expected_z = 10.0 * ((1.0 - (-2.0f32).exp()) / 2.0) - 10.0;
    if (p_drag[2] - expected_z).abs() > 1.0e-4 {
        return Err(format!(
            "Drag integration mismatch: got {}, expected {expected_z}",
            p_drag[2]
        ));
    }

    let mut solver = stateless_solver::UNiagaraStatelessModuleSolveVelocitiesAndForces::default();
    solver.parameters.velocity_bias = [0.0, 0.0, 100.0];
    solver.parameters.gravity_bias = [0.0, 0.0, -980.0];
    solver.parameters.cone_velocity_enabled = true;
    solver.set_cone_angles_degrees(0.0, 30.0);
    solver.parameters.cone_velocity_bias = 20.0;
    solver.parameters.cone_velocity_falloff = 0.5;
    solver.parameters.point_velocity_enabled = true;
    solver.parameters.point_velocity_bias = 10.0;
    solver.configure_noise(15.0, 50.0);

    let k = solver.simulate_particle(42, [1.0, 0.0, 0.0], [1.0, 0.0, 0.0], 2.0, 0.5, 0.45, 20.0);
    if !k.position[0].is_finite() || !k.velocity[2].is_finite() || k.position == k.previous_position
    {
        return Err(format!("Invalid stateless solved kinematics: {k:?}"));
    }
    Ok(())
}
