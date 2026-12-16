#[path = "niagara_param_def_preview_moviescene_and_module.rs"]
mod niagara_param_def_preview_moviescene_and_module;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::niagara_data_interface::{
    FNiagaraDISetShaderParametersContext, FNiagaraDIStructIncludeInfo, FShaderParamBindingRange,
};
use niagara::niagara_data_interface_static_mesh_indirect as sm_indirect;
use niagara::niagara_data_interface_utilities as di_utils;
use niagara::niagara_data_interface_virtual_texture_sample as vt_sample;
use niagara::niagara_data_interface_volume_texture::ENiagaraSamplerFilter;
use niagara::niagara_debugger_client as dbg_client;
use niagara::niagara_gpu_compute_debug as gpu_dbg;
use niagara::niagara_system_render_data::ENiagaraFeatureLevel;
use niagara::niagara_trace as trace;

/// Execute unit tests for debugger client, GPU compute debug, Niagara trace, static mesh indirect DI, and VT sample DI.
pub fn run() -> Result<(), String> {
    test_debugger_client()?;
    test_gpu_compute_debug()?;
    test_niagara_trace()?;
    test_static_mesh_indirect_and_vt_sample()?;
    niagara_param_def_preview_moviescene_and_module::run()?;
    Ok(())
}

/// Verify debugger client remote command allowlist, connection replacement, HUD playback, outliner, and SimCache capture.
fn test_debugger_client() -> Result<(), String> {
    if !dbg_client::is_remote_command_allowed("fx.Niagara.Debug.KillSpawned\n  stat particleperf 1")
        || dbg_client::is_remote_command_allowed("fx.Niagara.Debug.KillSpawnedEvil")
        || dbg_client::is_remote_command_allowed("   \n  ")
        || dbg_client::is_remote_command_allowed("stat particleperf\nexit")
    {
        return Err("Remote command allowlist word-boundary check failed".to_string());
    }

    let mut client = dbg_client::FNiagaraDebuggerClient::new(100, 200, "GameClient");
    if !client.handle_connection_request(100, 200, 7)
        || !client.handle_connection_request(100, 200, 9)
        || client.dropped_connections != 1
        || client.connection_sender_id != Some(9)
    {
        return Err("Debugger connection handshake/replacement failed".to_string());
    }
    if client.handle_exec_console_command(7, "stat particleperf")
        || !client.handle_exec_console_command(9, "stat particleperf")
    {
        return Err("Debugger sender authentication check failed".to_string());
    }

    let applied = client.update_debug_hud_settings(&dbg_client::FNiagaraDebugHudSettingsData {
        enabled: true,
        playback_mode: dbg_client::ENiagaraDebugPlaybackMode::Paused,
        playback_rate_enabled: true,
        playback_rate: 0.25,
        loop_enabled: true,
        loop_time_enabled: true,
        loop_time: 2.5,
        playback_step_frames: 3,
    });
    if applied.playback_mode != dbg_client::ENiagaraDebugPlaybackMode::Paused
        || (applied.playback_rate - 0.25).abs() > 1.0e-5
        || (applied.global_loop_time - 2.5).abs() > 1.0e-5
    {
        return Err(format!("Applied debug HUD settings mismatch: {applied:?}"));
    }

    // Outliner countdown: delay 2 frames, duplicate request ignored while active.
    if !client.update_outliner_settings(dbg_client::FNiagaraOutlinerCaptureSettings {
        trigger_capture: true,
        capture_delay_frames: 2,
        gather_perf_data: true,
    }) || client.update_outliner_settings(dbg_client::FNiagaraOutlinerCaptureSettings {
        trigger_capture: true,
        capture_delay_frames: 0,
        gather_perf_data: false,
    }) {
        return Err("Outliner capture duplicate guard failed".to_string());
    }
    while client.update_outliner() {}
    if client.outliner_captures_completed != 1 || client.perf_stats_listener_active {
        return Err("Outliner countdown completion state mismatch".to_string());
    }

    // SimCache capture delay 1 + capture 2 frames -> completes on tick 4.
    let known = ["World.CompA"];
    if !client.sim_cache_capture_request(
        dbg_client::FNiagaraSystemSimCacheCaptureRequest {
            component_name: "World.CompA".to_string(),
            capture_delay_frames: 1,
            capture_frames: 2,
        },
        &known,
    ) {
        return Err("SimCache capture request should queue for known component".to_string());
    }
    for _ in 0..4 {
        client.tick();
    }
    if !client.sim_cache_captures.is_empty()
        || client.completed_sim_caches.len() != 1
        || client.completed_sim_caches[0].captured_frames != 2
        || !client.completed_sim_caches[0].ended
    {
        return Err("SimCache capture delay/frame state machine mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraGpuComputeDebug watched textures, line indirect buffers, tick upload, and overlay layout.
fn test_gpu_compute_debug() -> Result<(), String> {
    let mut dbg = gpu_dbg::FNiagaraGpuComputeDebug::new(ENiagaraFeatureLevel::SM6);
    dbg.add_system_instance(10, "NS_Fluid");
    let desc = gpu_dbg::FNiagaraDebugTextureDesc {
        size: [256, 256, 1],
        format_id: 1,
        num_mips: 1,
        array_size: 1,
        is_cube: true,
    };
    dbg.add_attribute_texture(10, "Grid2D", desc, [2, 2, 0, 0], [0, 1, -1, -1], [0.0, 1.0]);
    dbg.add_attribute_texture(99, "Ignored", desc, [0; 4], [-1; 4], [0.0, 1.0]);
    if dbg.visualize_textures.len() != 1 || dbg.visualize_textures[0].last_copied_slices != 6 {
        return Err("Watched texture registration or cubemap slice count mismatch".to_string());
    }

    let placements = dbg.draw_debug_layout(1080, 12);
    if placements.len() != 1
        || placements[0].display_height != 128
        || placements[0].texture_y != 942
        || placements[0].label_y != 930
        || placements[0].label_text != "DataInterface: Grid2D, System: NS_Fluid"
    {
        return Err(format!("GPU debug overlay layout mismatch: {placements:?}"));
    }

    let draw = dbg.get_simulation_debug_draw_data(10, 512);
    draw.requires_update = true;
    draw.static_lines.push(gpu_dbg::FNiagaraDebugGpuLine {
        start: [0.0, 0.0, 0.0],
        end: [1.0, 2.0, 3.0],
        packed_color: 0xffff_ffff,
    });
    if draw.gpu_line_vertex_uints != 512 * gpu_dbg::NUM_UINTS_PER_LINE {
        return Err("GPU debug line buffer sizing mismatch".to_string());
    }
    dbg.tick();
    let after = &dbg.debug_draw_buffers[&10];
    if after.static_line_count != 1
        || !after.static_lines.is_empty()
        || after.uploaded_static_lines.len() != 1
        || after.gpu_line_indirect_args != [2, 0, 0, 0]
    {
        return Err("GPU debug tick upload/clear mismatch".to_string());
    }
    dbg.on_system_deallocated(10);
    if !dbg.visualize_textures.is_empty() || !dbg.debug_draw_buffers.is_empty() {
        return Err("OnSystemDeallocated did not clean up debug state".to_string());
    }
    Ok(())
}

/// Verify FNiagaraInsights component name formatting, channel gating, and trace event recording.
fn test_niagara_trace() -> Result<(), String> {
    let n1 = trace::build_component_name(
        Some("FireActor"),
        Some("Actor_0"),
        "NiagaraComp",
        Some("NS_Fire"),
    );
    let n2 = trace::build_component_name(Some(""), Some("Actor_0"), "NiagaraComp", None);
    if n1 != "FireActor.NiagaraComp,NS_Fire" || n2 != "Actor_0.NiagaraComp,nullptr" {
        return Err(format!("BuildComponentName mismatch: n1={n1} n2={n2}"));
    }

    let mut insights = trace::FNiagaraInsights::default();
    let comp = trace::FNiagaraTraceComponentInfo {
        actor_label: Some("FireActor"),
        actor_name: Some("Actor_0"),
        component_name: "NiagaraComp",
        system_name: Some("NS_Fire"),
        solo_reasons: 3,
        is_solo: true,
    };
    insights.notify_component_activate(&comp, true, false, false);
    if !insights.events.is_empty() {
        return Err("Inactive trace channel should drop events".to_string());
    }

    insights.channel_active = true;
    insights.update();
    insights.notify_component_activate(&comp, true, false, false);
    insights.notify_solo_mode_changed(Some(&comp), true, true, true); // complete -> ignored
    insights.notify_solo_mode_changed(Some(&comp), false, true, true);
    insights.notify_data_channel_write(Some("NDC_Hits"), Some("Emitter"), 5, true, true, false);
    if !insights.stats_listener_registered || insights.events.len() != 3 {
        return Err(format!(
            "Trace event count or listener state mismatch: {}",
            insights.events.len()
        ));
    }
    Ok(())
}

/// Verify StaticMeshIndirect PostCompile/RequiresEarlyViewData and VirtualTextureSample readiness/mip dims.
fn test_static_mesh_indirect_and_vt_sample() -> Result<(), String> {
    let scripts = vec![di_utils::FNiagaraUtilityScriptView {
        script_name: "ParticleGPU".to_string(),
        owner_name: "EmitGPU".to_string(),
        vm_executable_valid: false,
        called_vm_functions: Vec::new(),
        resolved_data_interfaces: vec![di_utils::FNiagaraResolvedDIInfo {
            compile_name: "SMIndirect".to_string(),
            resolved_variable: FNiagaraVariableBase::default(),
            resolved_data_interface_id: Some(888),
        }],
        gpu_param_infos: vec![di_utils::FNiagaraDIGPUParamInfo {
            data_interface_hlsl_symbol: "SMIndirect".to_string(),
            generated_functions: vec![di_utils::FNiagaraDIGeneratedFunction {
                definition_name: sm_indirect::QUERY_DISTANCE_FIELD_NAME.to_string(),
                instance_name: "SMIndirect_QueryDF".to_string(),
            }],
        }],
        execution_ready_store: di_utils::FNiagaraDIParameterStoreView::default(),
    }];
    let mut sm_di = sm_indirect::UNiagaraDataInterfaceStaticMeshIndirect::default();
    sm_di.post_compile(
        888,
        &scripts,
        &di_utils::FNiagaraDIParameterStoreView::default(),
    );
    if !sm_di.requires_early_view_data() || !sm_di.get_compiled_data().used_by_gpu {
        return Err("StaticMeshIndirect PostCompile distance-field detection failed".to_string());
    }
    let ctx = FNiagaraDISetShaderParametersContext {
        struct_includes: vec![FNiagaraDIStructIncludeInfo {
            struct_name: sm_indirect::DF_ATLAS_STRUCT.to_string(),
            parameter_offset: 64,
        }],
        parameter_ranges: vec![FShaderParamBindingRange {
            byte_offset: 64,
            byte_size: 16,
        }],
        ..Default::default()
    };
    let bind = sm_di.set_shader_parameters(&ctx, 16, 16);
    if !bind.distance_field_data_bound || !bind.static_mesh_manager_bound {
        return Err("StaticMeshIndirect shader struct binding check failed".to_string());
    }

    let mut vt = vt_sample::UNiagaraDataInterfaceVirtualTextureSample {
        texture: Some(vt_sample::FNiagaraVirtualTextureAsset {
            asset_id: 900,
            kind: vt_sample::EVirtualTextureSourceKind::Texture2D,
            surface_width: 1024,
            surface_height: 512,
            num_mips: 10,
            is_currently_virtual_textured: true,
            is_valid_low_level: true,
            is_fully_streamed_in: true,
            has_pending_init_or_streaming: false,
            is_compiling: false,
            allocated_vt: Some(vt_sample::FAllocatedVirtualTextureDesc {
                physical_texture_srv_id: 11,
                page_table_texture_0_id: 22,
                page_table_texture_1_id: None,
                sampler: ENiagaraSamplerFilter::Bilinear,
                packed_page_table_uniform: [[1, 2, 3, 4], [5, 6, 7, 8]],
                packed_uniform: [9, 10, 11, 12],
            }),
        }),
        ..Default::default()
    };
    vt.init_per_instance_data(5);
    vt.per_instance_tick(5, None, 999);
    if vt.vm_get_texture_dimensions(5, 2) != [256.0, 128.0]
        || vt.vm_get_texture_dimensions(5, 20) != [1.0, 1.0]
        || vt.vm_get_num_mip_levels(5) != 10
    {
        return Err("VirtualTextureSample mip dimensions or count mismatch".to_string());
    }
    let params = vt.set_shader_parameters(5, 999);
    if params.is_black_fallback
        || params.page_table_texture_0_id != 22
        || params.page_table_texture_1_id != 999
    {
        return Err(format!(
            "VirtualTextureSample shader params mismatch: {params:?}"
        ));
    }
    Ok(())
}
