#[path = "niagara_debugger_gpu_debug_trace_sm_indirect_vt_sample.rs"]
mod niagara_debugger_gpu_debug_trace_sm_indirect_vt_sample;
use niagara::compiled_data::{ENiagaraSimTarget, FNiagaraVariableBase};
use niagara::niagara_compilation_types as compile_types;
use niagara::niagara_component_settings as comp_settings;
use niagara::niagara_data_interface::FNiagaraDIFunctionSig;
use niagara::niagara_data_interface_array_impl as arr_impl;
use niagara::niagara_data_interface_utilities as di_utils;
use niagara::niagara_gpu_instance_count_manager::FNiagaraGPUInstanceCountManager;
use niagara::niagara_script::ENiagaraScriptCompileStatus;
use niagara::niagara_stateless_module_initialize_particle as init_mod;

/// Execute unit tests for array DI impl, compilation types, DI utilities, component settings, and stateless init.
pub fn run() -> Result<(), String> {
    test_array_di_impl()?;
    test_compilation_types()?;
    test_di_utilities()?;
    test_component_settings()?;
    test_stateless_initialize_particle()?;
    niagara_debugger_gpu_debug_trace_sm_indirect_vt_sample::run()?;
    Ok(())
}

/// Verify array DI function generation, legacy node upgrades, GPU counter +1 sentinel sizing, and SimCache dedup.
fn test_array_di_impl() -> Result<(), String> {
    let fns = arr_impl::FNiagaraDataInterfaceArrayImplInternal::get_functions(
        "NiagaraDataInterfaceArrayInt32",
        "Int",
        true,
        true,
        true,
    );
    if fns.len() != 13 {
        return Err(format!(
            "Expected 13 array DI functions with atomics, got {}",
            fns.len()
        ));
    }
    if !arr_impl::FNiagaraDataInterfaceArrayImplInternal::is_rw_function("AtomicAdd")
        || arr_impl::FNiagaraDataInterfaceArrayImplInternal::is_rw_function("Length")
    {
        return Err("IsRWFunction classification mismatch".to_string());
    }

    let mut legacy = arr_impl::FNiagaraArrayFunctionSignature {
        sig: FNiagaraDIFunctionSig {
            name: "SetValue".to_string(),
            input_types: vec!["Array".into(), "Int".into(), "Float".into()],
            output_types: Vec::new(),
        },
        function_version: arr_impl::ARRAY_FUNCTION_VERSION_INITIAL,
        requires_exec_pin: true,
        supports_cpu: true,
        supports_gpu: true,
        system_and_emitter_only: false,
    };
    if !arr_impl::FNiagaraDataInterfaceArrayImplInternal::upgrade_function_call(&mut legacy) {
        return Err("Expected legacy SetValue upgrade to return true".to_string());
    }
    if legacy.sig.name != "SetArrayElem"
        || legacy.sig.input_types != vec!["Array", "Bool", "Int", "Float"]
    {
        return Err(format!("Legacy upgrade mismatch: {:?}", legacy.sig));
    }

    let mut count_mgr = FNiagaraGPUInstanceCountManager::new();
    let mut rt = arr_impl::FNDIArrayInstanceDataRenderThreadBase::default();
    rt.initialize(&mut count_mgr, 4, true);
    rt.update_data_internal(
        &mut count_mgr,
        3,
        4,
        4,
        arr_impl::ENDIArrayPixelFormat::R32Float,
    );
    if rt.array_num_bytes != 20 || count_mgr.get_count(rt.count_offset) != 3 {
        return Err("RW array +1 sentinel size or count update mismatch".to_string());
    }
    rt.backing_bytes[0..12].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
    let mut cache = arr_impl::UNDIArraySimCacheData::default();
    rt.sim_cache_write_frame(&count_mgr, &mut cache, 0, 4);
    rt.sim_cache_write_frame(&count_mgr, &mut cache, 1, 4);
    if cache.gpu_frame_data.len() != 2
        || cache.gpu_frame_data[0].num_elements != 3
        || cache.gpu_frame_data[0].data_offset != cache.gpu_frame_data[1].data_offset
    {
        return Err("SimCacheWriteFrame deduplication mismatch".to_string());
    }
    rt.destroy(&mut count_mgr);
    Ok(())
}

/// Verify VM shader format CVar override, Spawn/Update attribute consistency check, and 2-pass Apply.
fn test_compilation_types() -> Result<(), String> {
    if compile_types::get_vm_shader_format_name(1, false) != "VVM_DXC"
        || compile_types::get_vm_shader_format_name(-1, true) != "VVM_1_0"
        || compile_types::get_vm_shader_format_name(0, true) != "VVM_DXC"
    {
        return Err("VM shader format CVar precedence mismatch".to_string());
    }

    let mut task = compile_types::FNiagaraActiveCompilationAsyncTask {
        forced: true,
        ..Default::default()
    };
    task.compile_results.compile_result_map.insert(
        "SysSpawn".to_string(),
        compile_types::FNiagaraScriptAsyncCompileData {
            source_compile_id: 10,
            exe_data: Some(compile_types::FNiagaraCompiledExeData {
                attributes: vec!["System.Age".into(), "System.Extra".into()],
                last_compile_status: ENiagaraScriptCompileStatus::UpToDate,
                last_compile_events: Vec::new(),
            }),
            rapid_iteration_parameters: vec!["RI.Speed".into()],
            ..Default::default()
        },
    );
    task.compile_results.compile_result_map.insert(
        "SysUpdate".to_string(),
        compile_types::FNiagaraScriptAsyncCompileData {
            source_compile_id: 20,
            exe_data: Some(compile_types::FNiagaraCompiledExeData {
                attributes: vec!["System.Age".into()],
                last_compile_status: ENiagaraScriptCompileStatus::UpToDate,
                last_compile_events: Vec::new(),
            }),
            ..Default::default()
        },
    );
    if task.validate_consistent_results("SysSpawn", "SysUpdate") {
        return Err("Expected Spawn/Update attribute mismatch to fail validation".to_string());
    }
    let spawn_exe = task.compile_results.compile_result_map["SysSpawn"]
        .exe_data
        .as_ref()
        .ok_or_else(|| "Missing spawn exe data".to_string())?;
    if spawn_exe.last_compile_status != ENiagaraScriptCompileStatus::Error
        || spawn_exe.last_compile_events.len() != 1
    {
        return Err("Forced mismatch should mark Spawn script Error with event".to_string());
    }

    // Apply: SysSpawn edited in flight keeps source_compile_id=10; SysUpdate takes post_ri=25.
    task.compile_results.exposed_variables = vec!["User.Intensity".into()];
    let mut targets = compile_types::FTargetScriptStateMap::new();
    targets.insert(
        "SysSpawn".to_string(),
        compile_types::FNiagaraTargetScriptState {
            script_name: "SysSpawn".to_string(),
            current_compile_id: 99,
            post_ri_compile_id: 15,
            ..Default::default()
        },
    );
    targets.insert(
        "SysUpdate".to_string(),
        compile_types::FNiagaraTargetScriptState {
            script_name: "SysUpdate".to_string(),
            current_compile_id: 20,
            post_ri_compile_id: 25,
            ..Default::default()
        },
    );
    let mut exposed = Vec::new();
    task.apply(&mut targets, &mut exposed, false);
    if targets["SysSpawn"].applied_compile_id != 10
        || targets["SysUpdate"].applied_compile_id != 25
        || exposed != vec!["User.Intensity"]
    {
        return Err("Two-pass Apply edited-in-flight ID or exposed sync mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraDataInterfaceUtilities VM/GPU function and system instance DI traversal.
fn test_di_utilities() -> Result<(), String> {
    let user_var = FNiagaraVariableBase {
        name: "User.MyCurve".to_string(),
        type_name: "NiagaraDataInterfaceCurve".to_string(),
        ..Default::default()
    };
    let store = di_utils::FNiagaraDIParameterStoreView {
        entries: vec![di_utils::FNiagaraParamStoreDIEntry {
            variable: user_var.clone(),
            data_interface_id: Some(777),
        }],
    };
    let scripts = vec![di_utils::FNiagaraUtilityScriptView {
        script_name: "ParticleUpdate".to_string(),
        owner_name: "EmitterA".to_string(),
        vm_executable_valid: true,
        called_vm_functions: vec![di_utils::FNiagaraVMExternalFuncBinding {
            name: "SampleCurve".to_string(),
            owner_name: "CurveDI".to_string(),
        }],
        resolved_data_interfaces: vec![di_utils::FNiagaraResolvedDIInfo {
            compile_name: "CurveDI".to_string(),
            resolved_variable: user_var,
            resolved_data_interface_id: Some(111),
        }],
        gpu_param_infos: vec![di_utils::FNiagaraDIGPUParamInfo {
            data_interface_hlsl_symbol: "CurveDI".to_string(),
            generated_functions: vec![di_utils::FNiagaraDIGeneratedFunction {
                definition_name: "SampleCurve".to_string(),
                instance_name: "CurveDI_SampleCurve".to_string(),
            }],
        }],
        execution_ready_store: store.clone(),
    }];

    let mut vm_hits = Vec::new();
    di_utils::for_each_vm_function(777, &scripts, &store, |s, b| {
        vm_hits.push(format!("{s}:{}", b.name));
        true
    });
    let mut gpu_hits = Vec::new();
    di_utils::for_each_gpu_function(777, &scripts, &store, |s, g| {
        gpu_hits.push(format!("{s}:{}", g.definition_name));
        true
    });
    if vm_hits != vec!["ParticleUpdate:SampleCurve"]
        || gpu_hits != vec!["ParticleUpdate:SampleCurve"]
    {
        return Err(format!(
            "DI utilities traversal mismatch: vm={vm_hits:?} gpu={gpu_hits:?}"
        ));
    }

    let sys_inst = di_utils::FNiagaraUtilitySystemInstanceView {
        system_name: "NS_Test".to_string(),
        simulation_valid: true,
        override_params: Some(store.clone()),
        emitters: vec![di_utils::FNiagaraUtilityEmitterInstanceView {
            emitter_name: "EmitterA".to_string(),
            is_stateful: true,
            is_disabled: false,
            sim_target: ENiagaraSimTarget::GPUComputeSim,
            gpu_combined_params: Some(store),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut owners = Vec::new();
    di_utils::for_each_data_interface_in_system_instance(&sys_inst, |ctx| {
        owners.push(ctx.owner_object_name.clone());
        true
    });
    if owners != vec!["NS_Test", "EmitterA"] {
        return Err(format!("SystemInstance DI owners mismatch: {owners:?}"));
    }
    Ok(())
}

/// Verify FNiagaraComponentSettings deny lists, wildcard matching, 4-tuple GPU rules, and Float16 gating.
fn test_component_settings() -> Result<(), String> {
    let mut state = comp_settings::FNiagaraComponentSettingsState::default();
    state.update_system_deny_list("NS_BadA,NS_BadB");
    if state.is_system_allowed_to_run("NS_BadA") || !state.is_system_allowed_to_run("NS_Good") {
        return Err("System deny list evaluation mismatch".to_string());
    }
    state.update_emitter_deny_list("NS_A:EmitBan", "NS_A:GpuBan", "UNiagaraDataInterfaceEvil");
    let di_types = vec!["UNiagaraDataInterfaceEvil".to_string()];
    if state.is_emitter_allowed_to_run(&comp_settings::FNiagaraEmitterAllowCheck {
        system_name: "NS_A",
        emitter_name: "EmitBan",
        sim_target: ENiagaraSimTarget::CPUSim,
        gpu_resolved_di_types: &[],
        total_half_components: 0,
    }) || state.is_emitter_allowed_to_run(&comp_settings::FNiagaraEmitterAllowCheck {
        system_name: "NS_A",
        emitter_name: "EmitOk",
        sim_target: ENiagaraSimTarget::GPUComputeSim,
        gpu_resolved_di_types: &di_types,
        total_half_components: 0,
    }) {
        return Err("Emitter or GPU DI deny list failed".to_string());
    }

    state.gpu_deny_list_string = ",,*BadCpu*,*BadGpu*+Linux,,,".to_string();
    state.request_update_settings();
    let mut env = comp_settings::FNiagaraHardwareEnvironment {
        cpu_brand: "Vendor BadCpu 9000".to_string(),
        gpu_brand: "Vendor BadGpu X".to_string(),
        ..Default::default()
    };
    state.update_settings(&env);
    if state.allow_gpu_emitters {
        return Err("4-tuple wildcard GPU deny rule should disable GPU emitters".to_string());
    }

    // Re-enable GPU emitters but disable Float16 UAV -> compressed half GPU emitter disallowed.
    state.gpu_deny_list_string.clear();
    env.float16_uav_supported = false;
    state.request_update_settings();
    state.update_settings(&env);
    if !state.allow_gpu_emitters || state.allow_gpu_compute_float16 {
        return Err("Float16 UAV capability detection mismatch".to_string());
    }
    if state.is_emitter_allowed_to_run(&comp_settings::FNiagaraEmitterAllowCheck {
        system_name: "NS_Clean",
        emitter_name: "HalfGpu",
        sim_target: ENiagaraSimTarget::GPUComputeSim,
        gpu_resolved_di_types: &[],
        total_half_components: 2,
    }) {
        return Err(
            "GPU emitter using Float16 should be blocked when UAV Float16 unsupported".to_string(),
        );
    }
    Ok(())
}

/// Verify stateless InitializeParticle uniform flags, system scaling, simulate, and output variable filtering.
fn test_stateless_initialize_particle() -> Result<(), String> {
    let module = init_mod::UNiagaraStatelessModuleInitializeParticle {
        initial_position_distribution: [1.0, 2.0, 3.0],
        sprite_size_distribution: init_mod::FStatelessRangeVec2 {
            min: [4.0, 4.0],
            max: [8.0, 8.0],
            is_uniform: true,
        },
        ribbon_width_distribution: init_mod::FStatelessRangeFloat { min: 2.0, max: 2.0 },
        ..Default::default()
    };
    let built = module.build_emitter_data();
    let sys_scale = init_mod::FNiagaraStatelessSystemScaleBuildData {
        scale_initial_sprite_size: true,
        scale_initial_sprite_size_by_single_axis: false,
        scale_initial_sprite_size_axis: 0,
        scale_initial_sprite_size_scale_amount: 0.5,
        scale_initial_ribbon_width: true,
        scale_initial_ribbon_width_by_single_axis: true,
        scale_initial_ribbon_width_scaling_axis: 1,
        scale_initial_ribbon_width_scale_amount: 1.0,
    };
    // transform_scale=[1,3,2]: max=3 -> lerp(1,3,0.5)=2.0 for sprite; axis 1=3.0 for ribbon.
    let params = init_mod::UNiagaraStatelessModuleInitializeParticle::set_shader_parameters(
        &built,
        [1.0, 3.0, 2.0],
        Some(&sys_scale),
    );
    if (params.sprite_size_bias[0] - 8.0).abs() > 1.0e-5
        || (params.ribbon_width_bias - 6.0).abs() > 1.0e-5
    {
        return Err(format!("System scale math mismatch: {params:?}"));
    }

    let mut particles = [init_mod::FStatelessInitParticleState::default(); 2];
    init_mod::UNiagaraStatelessModuleInitializeParticle::particle_simulate(&params, &mut particles);
    for p in &particles {
        if (p.sprite_size[0] - p.sprite_size[1]).abs() > 1.0e-5
            || p.previous_position != p.position
            || p.previous_sprite_size != p.sprite_size
        {
            return Err(format!("Uniform sprite or Previous* copy mismatch: {p:?}"));
        }
    }
    let used_vars = module.get_output_variables(init_mod::EStatelessVariableFilter::Used);
    let all_vars = module.get_output_variables(init_mod::EStatelessVariableFilter::None);
    if used_vars.contains(&"Particles.RibbonWidth") || !all_vars.contains(&"Particles.RibbonWidth")
    {
        return Err("RibbonWidth output variable filtering mismatch".to_string());
    }
    Ok(())
}
