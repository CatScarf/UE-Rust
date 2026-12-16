#[path = "niagara_stateless_gbuffer_ribbon_and_simcache_json.rs"]
mod niagara_stateless_gbuffer_ribbon_and_simcache_json;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::niagara_compute_execution_context as compute_ctx;
use niagara::niagara_data_channel::UNiagaraDataChannel;
use niagara::niagara_data_channel_gameplay_burst as burst;
use niagara::niagara_data_interface_array as arr_base;
use niagara::niagara_data_interface_array_impl::{
    ENDIArrayPixelFormat, FNDIArraySimCacheDataFrame,
};
use niagara::niagara_data_interface_rw::INDEX_NONE_U32;
use niagara::niagara_data_interface_utilities as di_utils;
use niagara::niagara_data_interface_volume_texture::ENiagaraTextureDimension;
use niagara::niagara_empty_uav_pool as uav_pool;
use niagara::niagara_gpu_instance_count_manager::FNiagaraGPUInstanceCountManager;
use niagara::niagara_gpu_readback_manager::FNiagaraGpuReadbackManager;
use niagara::simulation_stage_compile_data::ENiagaraIterationSource;

/// Execute unit tests for compute execution context, GPU readback manager, empty UAV pool, array DI base, and GameplayBurst.
pub fn run() -> Result<(), String> {
    test_compute_execution_context()?;
    test_gpu_readback_manager()?;
    test_empty_uav_pool()?;
    test_array_di_base_and_sim_cache()?;
    test_gameplay_burst_routing()?;
    niagara_stateless_gbuffer_ribbon_and_simcache_json::run()?;
    Ok(())
}

/// Verify FNiagaraComputeExecutionContext stage checks, DI mismatch validation, CB packing, and reset.
fn test_compute_execution_context() -> Result<(), String> {
    let mut ctx = compute_ctx::FNiagaraComputeExecutionContext::default();
    ctx.init_params(
        vec![compute_ctx::FComputeStageMetaData {
            iteration_source_type: ENiagaraIterationSource::DataInterface,
            iteration_data_interface: "Grid2D".to_string(),
            output_destinations: vec!["Grid2D".to_string()],
            input_data_interfaces: vec!["SourceTex".to_string()],
        }],
        vec!["UNiagaraDataInterfaceGrid2D".to_string()],
        true,
    );
    if !ctx.is_output_stage("Grid2D", 0)
        || !ctx.is_input_stage("SourceTex", 0)
        || !ctx.is_iteration_stage("Grid2D", 0)
        || ctx.find_iteration_interface(&["Other", "Grid2D"], 0) != Some(1)
    {
        return Err("ComputeExecutionContext stage query mismatch".to_string());
    }

    ctx.bound_di_class_names = vec!["UNiagaraDataInterfaceWrong".to_string()];
    ctx.dirty_data_interfaces();
    if ctx.tick().is_ok() {
        return Err("Mismatched DI class name should fail Tick validation".to_string());
    }
    ctx.bound_di_class_names = vec!["UNiagaraDataInterfaceGrid2D".to_string()];
    ctx.tick()?;

    // 12-byte param -> 16-byte aligned CB; interpolated spawn doubles to 32 bytes.
    ctx.combined_param_store.parameter_size = 12;
    ctx.combined_param_store.parameter_data = vec![0u8; 24];
    ctx.combined_param_store.parameter_data[0..4].copy_from_slice(&1.5f32.to_le_bytes());
    ctx.post_tick();
    let cb = ctx.write_constant_buffer_instance_data();
    if cb.external_param_data_size != 32
        || cb.external_param_data[0..4] != 1.5f32.to_le_bytes()
        || cb.external_param_data[16..20] != 1.5f32.to_le_bytes()
    {
        return Err("Interpolated constant buffer alignment or prev copy mismatch".to_string());
    }

    let mut count_mgr = FNiagaraGPUInstanceCountManager::new();
    ctx.count_offset_rt = count_mgr.acquire_entry();
    ctx.set_translucent_data_to_render(Some(42));
    ctx.reset_internal(Some(&mut count_mgr));
    if ctx.count_offset_rt != INDEX_NONE_U32
        || ctx.translucent_data_to_render_id.is_some()
        || !count_mgr.has_entries_pending_free()
    {
        return Err("ResetInternal did not free count entry or clear render buffers".to_string());
    }
    Ok(())
}

/// Verify FNiagaraGpuReadbackManager FIFO ordering, RDG post-execute staging, and WaitCompletion.
fn test_gpu_readback_manager() -> Result<(), String> {
    let mut mgr = FNiagaraGpuReadbackManager::new();
    mgr.enqueue_readback(1, &[10, 20, 30, 40], 1, 2);
    mgr.enqueue_readbacks(2, &[(&[1, 2], 0, 2), (&[3, 4, 5], 1, 2)]);
    mgr.enqueue_rdg_readback(3, &[(&[99, 88], 0, 2)]);

    // Second fence signaled while first is still pending -> strict FIFO blocks both!
    mgr.set_readback_status(1, true, true);
    if mgr.tick() != 0 || mgr.pending_count() != 2 || mgr.deferred_count() != 1 {
        return Err("FIFO head-of-line blocking violated in GpuReadbackManager".to_string());
    }

    // Signal first -> both 1 and 2 drain in order.
    mgr.set_readback_status(0, true, true);
    if mgr.tick() != 2 || mgr.completed_deliveries.len() != 2 {
        return Err("Expected 2 FIFO readbacks to complete".to_string());
    }
    if mgr.completed_deliveries[0].buffers[0] != vec![20, 30]
        || mgr.completed_deliveries[1].buffers[1] != vec![4, 5]
    {
        return Err("Readback payload slices mismatch".to_string());
    }

    // WaitCompletion flushes deferred RDG readback ignoring fence state.
    if mgr.wait_completion() != 1 || mgr.completed_deliveries[2].tag != 3 {
        return Err("WaitCompletion did not flush deferred RDG readback".to_string());
    }
    Ok(())
}

/// Verify FNiagaraEmptyUAVPool scope enforcement, nested scope reuse, and Tick RDG clearing.
fn test_empty_uav_pool() -> Result<(), String> {
    let mut pool = uav_pool::FNiagaraEmptyUAVPool::new();
    if pool
        .get_empty_uav_from_pool(
            ENDIArrayPixelFormat::R32Float,
            uav_pool::ENiagaraEmptyUAVType::Buffer,
        )
        .is_ok()
    {
        return Err("Pool access outside scope must fail".to_string());
    }

    pool.begin_uav_scope();
    let u0 = pool.get_empty_uav_from_pool(
        ENDIArrayPixelFormat::R32Float,
        uav_pool::ENiagaraEmptyUAVType::Buffer,
    )?;
    let u1 = pool.get_empty_uav_from_pool(
        ENDIArrayPixelFormat::R32Float,
        uav_pool::ENiagaraEmptyUAVType::Buffer,
    )?;
    if u0.id == u1.id || pool.total_allocated_rhi_uavs() != 2 {
        return Err("Consecutive empty UAVs in same scope must be distinct".to_string());
    }
    pool.end_uav_scope();

    // New scope reuses u0 without allocating new RHI resources.
    pool.begin_uav_scope();
    let u0_reused = pool.get_empty_uav_from_pool(
        ENDIArrayPixelFormat::R32Float,
        uav_pool::ENiagaraEmptyUAVType::Buffer,
    )?;
    pool.end_uav_scope();
    if u0_reused.id != u0.id || pool.total_allocated_rhi_uavs() != 2 {
        return Err("EmptyUAVPool did not reuse UAV across scopes".to_string());
    }

    pool.begin_rdg_uav_scope();
    let r0 = pool.get_empty_rdg_texture_uav(
        ENDIArrayPixelFormat::R32Float,
        ENiagaraTextureDimension::Texture3D,
    )?;
    pool.end_rdg_uav_scope();
    pool.tick();
    pool.begin_rdg_uav_scope();
    let r1 = pool.get_empty_rdg_texture_uav(
        ENDIArrayPixelFormat::R32Float,
        ENiagaraTextureDimension::Texture3D,
    )?;
    pool.end_rdg_uav_scope();
    if r1 == r0 {
        return Err("Tick() should clear transient RDG UAV pools".to_string());
    }
    Ok(())
}

/// Verify UNiagaraDataInterfaceArrayBase read/write feedback conflict and SimCache sub-slice dedup/compare.
fn test_array_di_base_and_sim_cache() -> Result<(), String> {
    let scripts = vec![
        di_utils::FNiagaraUtilityScriptView {
            script_name: "ReadGPU".to_string(),
            owner_name: "ReaderEmitter".to_string(),
            resolved_data_interfaces: vec![di_utils::FNiagaraResolvedDIInfo {
                compile_name: "Arr".to_string(),
                resolved_variable: FNiagaraVariableBase::default(),
                resolved_data_interface_id: Some(50),
            }],
            gpu_param_infos: vec![di_utils::FNiagaraDIGPUParamInfo {
                data_interface_hlsl_symbol: "Arr".to_string(),
                generated_functions: vec![di_utils::FNiagaraDIGeneratedFunction {
                    definition_name: "Get".to_string(),
                    instance_name: "Arr_Get".to_string(),
                }],
            }],
            ..Default::default()
        },
        di_utils::FNiagaraUtilityScriptView {
            script_name: "WriteGPU".to_string(),
            owner_name: "WriterEmitter".to_string(),
            resolved_data_interfaces: vec![di_utils::FNiagaraResolvedDIInfo {
                compile_name: "Arr".to_string(),
                resolved_variable: FNiagaraVariableBase::default(),
                resolved_data_interface_id: Some(50),
            }],
            gpu_param_infos: vec![di_utils::FNiagaraDIGPUParamInfo {
                data_interface_hlsl_symbol: "Arr".to_string(),
                generated_functions: vec![di_utils::FNiagaraDIGeneratedFunction {
                    definition_name: "SetArrayElem".to_string(),
                    instance_name: "Arr_Set".to_string(),
                }],
            }],
            ..Default::default()
        },
    ];
    let errors = arr_base::UNiagaraDataInterfaceArrayBase::get_feedback(
        50,
        &scripts,
        &di_utils::FNiagaraDIParameterStoreView::default(),
    );
    if errors.len() != 1 || errors[0].summary != "GPU array read and write conflict" {
        return Err(format!(
            "Expected GPU array RW conflict error, got {errors:?}"
        ));
    }

    let mut s1 = arr_base::FArraySimCacheStorage::default();
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&1.0f32.to_le_bytes());
    bytes.extend_from_slice(&2.0f32.to_le_bytes());
    let o0 = s1.find_or_add_data(&bytes);
    let o_sub = s1.find_or_add_data(&2.0f32.to_le_bytes());
    if o0 != 0 || o_sub != 4 {
        return Err(format!(
            "Sub-slice dedup offset mismatch: o0={o0} o_sub={o_sub}"
        ));
    }
    s1.cpu_frame_data.push(FNDIArraySimCacheDataFrame {
        num_elements: 2,
        data_offset: o0,
    });
    let s2 = s1.clone();
    arr_base::UNiagaraDataInterfaceArrayBase::sim_cache_compare_frame_f32(&s1, &s2, 0, Some(1e-5))?;
    Ok(())
}

/// Verify GameplayBurst grid-cell routing, gameplay-tag separation, and attached-owner routing.
fn test_gameplay_burst_routing() -> Result<(), String> {
    let ch = UNiagaraDataChannel::new(1, "NDC_Burst", Vec::new());
    let mut handler = burst::UNiagaraDataChannelHandlerGameplayBurst::new(ch);

    let mut ctx_a = burst::FNDCAccessContextGameplayBurst {
        location: [1100.0, 1100.0, 1100.0],
        override_location: true,
        gameplay_tag: "FX.Fire".to_string(),
        ..Default::default()
    };
    let mut ctx_b = burst::FNDCAccessContextGameplayBurst {
        location: [1400.0, 1300.0, 1200.0],
        override_location: true,
        gameplay_tag: "FX.Fire".to_string(),
        ..Default::default()
    };
    let mut ctx_tag2 = burst::FNDCAccessContextGameplayBurst {
        location: [1100.0, 1100.0, 1100.0],
        override_location: true,
        gameplay_tag: "FX.Ice".to_string(),
        ..Default::default()
    };
    let mut ctx_far = burst::FNDCAccessContextGameplayBurst {
        location: [26100.0, 1100.0, 1100.0],
        override_location: true,
        gameplay_tag: "FX.Fire".to_string(),
        ..Default::default()
    };

    let (ka, _) = handler.find_or_create_entry(&mut ctx_a);
    let (kb, _) = handler.find_or_create_entry(&mut ctx_b);
    let (k_tag2, _) = handler.find_or_create_entry(&mut ctx_tag2);
    let (k_far, _) = handler.find_or_create_entry(&mut ctx_far);
    if ka != kb || ka == k_tag2 || ka == k_far {
        return Err("GameplayBurst cell/tag routing key mismatch".to_string());
    }

    // Attached path routes by owner unique_id regardless of world location.
    let owner1 = burst::FGameplayBurstComponentInfo {
        unique_id: 101,
        location: [1100.0, 1100.0, 1100.0],
        is_valid: true,
        ..Default::default()
    };
    let owner2 = burst::FGameplayBurstComponentInfo {
        unique_id: 202,
        location: [1100.0, 1100.0, 1100.0],
        is_valid: true,
        ..Default::default()
    };
    let mut att1a = burst::FNDCAccessContextGameplayBurst {
        owner: Some(owner1.clone()),
        location: [1100.0, 1100.0, 1100.0],
        force_attach_to_owning_component: true,
        ..Default::default()
    };
    let mut att1b = burst::FNDCAccessContextGameplayBurst {
        owner: Some(owner1),
        location: [99999.0, 0.0, 0.0],
        force_attach_to_owning_component: true,
        ..Default::default()
    };
    let mut att2 = burst::FNDCAccessContextGameplayBurst {
        owner: Some(owner2),
        location: [1100.0, 1100.0, 1100.0],
        force_attach_to_owning_component: true,
        ..Default::default()
    };
    let (k1a, entry1) = handler.find_or_create_entry(&mut att1a);
    let has_tag = entry1
        .spawned_tags
        .iter()
        .any(|t| t == burst::ATTACHED_COMPONENT_TAG);
    let (k1b, _) = handler.find_or_create_entry(&mut att1b);
    let (k2, _) = handler.find_or_create_entry(&mut att2);
    if !has_tag || k1a != k1b || k1a == k2 {
        return Err("GameplayBurst attached-owner routing mismatch".to_string());
    }
    Ok(())
}
