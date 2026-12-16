#[path = "niagara_spline_and_collision_query_di.rs"]
mod niagara_spline_and_collision_query_di;
use niagara::ndi_render_target_sim_cache_data::{
    ENDIRenderTargetPixelFormat, UNDIRenderTargetSimCacheData,
};
use niagara::niagara_data_interface_platform_set::FNiagaraPlatformSetMask;
use niagara::niagara_data_interface_render_target2d as rt2d;
use niagara::niagara_data_interface_texture_impl as ndi_tex;
use niagara::niagara_effect_type_impl as fx_type;

/// Execute unit tests for UNiagaraEffectType, UNiagaraDataInterfaceTexture, and UNiagaraDataInterfaceRenderTarget2D.
pub fn run() -> Result<(), String> {
    test_effect_type_scalability_and_significance()?;
    test_texture_di_lifecycle_and_upgrade()?;
    test_render_target_2d_lifecycle_hazards_and_mips()?;
    niagara_spline_and_collision_query_di::run()?;
    Ok(())
}

/// Verify EffectType active scalability matching, distance/age significance, baselines, and CSV names.
fn test_effect_type_scalability_and_significance() -> Result<(), String> {
    let mut et = fx_type::UNiagaraEffectType {
        name: "Explosions".to_string(),
        update_frequency: fx_type::ENiagaraEffectTypeUpdateFrequency::High,
        ..Default::default()
    };
    et.post_load_init_legacy_significance();
    if et.significance_handler != Some(fx_type::ENiagaraSignificanceHandlerKind::Distance) {
        return Err("EffectType PostLoad significance handler mismatch".to_string());
    }
    let mut high_settings = fx_type::FNiagaraEffectSystemScalabilitySettings {
        platforms: FNiagaraPlatformSetMask {
            quality_level_mask: 0b1100,
            device_profile_overrides: Vec::new(),
        },
        cull_by_distance: true,
        max_distance: 5000.0,
        ..Default::default()
    };
    high_settings.post_load_migrate_legacy_visibility(true, 2.5);
    et.system_scalability_settings.push(high_settings);

    let active = et.get_active_system_scalability_settings(2, "Desktop");
    if !active.cull_by_distance
        || !active.visibility_culling.cull_when_not_rendered
        || (active.visibility_culling.max_time_without_render - 2.5).abs() > 1e-5
    {
        return Err("EffectType active scalability mismatch".to_string());
    }

    let entries = [
        fx_type::FEffectSignificanceManagedEntry {
            preview_lod_distance: None,
            lod_distance: 100.0,
            age: 2.0,
        },
        fx_type::FEffectSignificanceManagedEntry {
            preview_lod_distance: Some(25.0),
            lod_distance: 500.0,
            age: 0.5,
        },
    ];
    let mut states = [
        fx_type::FEffectSignificanceState {
            system_data_index: 0,
            culled: false,
            dirty: false,
            significance: 0.0,
        },
        fx_type::FEffectSignificanceState {
            system_data_index: 0,
            culled: false,
            dirty: false,
            significance: 0.0,
        },
    ];
    let sys_data = [fx_type::FEffectSignificanceSystemData {
        needs_significance_for_active_or_dirty: true,
        needs_significance_for_culled: false,
    }];
    let mut indices = Vec::new();
    fx_type::ENiagaraSignificanceHandlerKind::Distance.calculate_significance(
        &entries,
        &mut states,
        &sys_data,
        &mut indices,
    );
    if indices != vec![0, 1]
        || (states[0].significance - 0.01).abs() > 1e-6
        || (states[1].significance - 0.04).abs() > 1e-6
    {
        return Err("EffectType distance significance mismatch".to_string());
    }

    et.populate_perf_stat_names();
    et.update_perf_baseline_stats(fx_type::FNiagaraPerfBaselineStats {
        per_instance_avg_gt_ms: 0.25,
        ..Default::default()
    });
    if et.csv_stats.total != "FXType_Total/Explosions" || !et.is_perf_baseline_valid() {
        return Err("EffectType CSV/baseline state mismatch".to_string());
    }
    et.invalidate_perf_baseline();
    if et.is_perf_baseline_valid() {
        return Err("EffectType InvalidatePerfBaseline failed".to_string());
    }
    Ok(())
}

/// Verify UNiagaraDataInterfaceTexture tick sync, mip dimensions, shader fallback, and upgrades.
fn test_texture_di_lifecycle_and_upgrade() -> Result<(), String> {
    let default_tex = ndi_tex::FNiagaraBoundTextureDesc {
        texture_id: 700,
        size: [512, 256],
        mip_levels: 10,
        has_custom_sampler: true,
    };
    let mut di = ndi_tex::UNiagaraDataInterfaceTexture::new(Some(default_tex), "User.Tex");
    let mut inst = di.init_per_instance_data();
    di.per_instance_tick(1, &mut inst, None);

    let dims = di.vm_get_texture_dimensions(&inst, &[0, 2, 12]);
    if dims != vec![[512.0, 256.0], [128.0, 64.0], [1.0, 1.0]]
        || di.vm_get_num_mip_levels(&inst, 2) != vec![10, 10]
        || di.vm_sample_texture(1) != vec![[1.0, 0.0, 1.0, 1.0]]
    {
        return Err("Texture DI VM methods mismatch".to_string());
    }
    let sp = di.set_shader_parameters(1, true);
    if sp.bound_texture_id != Some(700) || sp.uses_black_fallback || sp.uses_point_sampler {
        return Err("Texture DI SetShaderParameters mismatch".to_string());
    }
    di.proxy.post_simulate(1, true);
    if di.proxy.instance_data_rt[&1]
        .transient_rdg_texture_id
        .is_some()
    {
        return Err("Texture DI PostSimulate did not clear transient RDG ref".to_string());
    }

    let mut legacy = ndi_tex::FTextureFunctionCallInfo {
        name: "TextureDimensions2D".to_string(),
        function_version: ndi_tex::NDI_TEXTURE_VERSION_INITIAL,
        input_names: vec!["Texture".to_string()],
    };
    if !ndi_tex::UNiagaraDataInterfaceTexture::upgrade_function_call(&mut legacy)
        || legacy.name != ndi_tex::GET_TEXTURE_DIMENSIONS_NAME
        || legacy.input_names.last().map(String::as_str) != Some("MipLevel")
    {
        return Err("Texture DI UpgradeFunctionCall mismatch".to_string());
    }
    Ok(())
}

/// Verify UNiagaraDataInterfaceRenderTarget2D upgrades, allocation, RW hazard fallback, and mips.
fn test_render_target_2d_lifecycle_hazards_and_mips() -> Result<(), String> {
    let mut call = rt2d::FRt2DFunctionCallInfo {
        name: "SetRenderTargetValue".to_string(),
        function_version: rt2d::RT2D_FUNC_VER_INITIAL,
        input_names: vec![
            "RenderTarget".to_string(),
            "IndexX".to_string(),
            "IndexY".to_string(),
            "Value".to_string(),
        ],
    };
    if !rt2d::UNiagaraDataInterfaceRenderTarget2D::upgrade_function_call(&mut call)
        || call.input_names[1] != "Enabled"
    {
        return Err("RT2D UpgradeFunctionCall failed".to_string());
    }

    let mut di = rt2d::UNiagaraDataInterfaceRenderTarget2D {
        size: [128, 64],
        mip_map_generation: rt2d::ENiagaraRt2DMipMapGeneration::PostStage,
        ..Default::default()
    };
    let mut inst = di.init_per_instance_data();
    if di.vm_get_num_mip_levels(&inst) != 8 {
        return Err("RT2D floor_log2 mip count mismatch".to_string());
    }
    if !di.vm_set_size(&mut inst, 1, 256, 128, true) || inst.size != [256, 128] {
        return Err("RT2D VMSetSize failed".to_string());
    }
    di.per_instance_tick_post_simulate(10, &mut inst);
    if di.proxy.get_dispatch_args(10) != Some([256, 128]) {
        return Err("RT2D GetDispatchArgs mismatch".to_string());
    }

    // Simultaneous read+write in the same stage triggers black SRV hazard fallback.
    let hazard = di.set_shader_parameters(10, true, true);
    if !hazard.rw_texture_bound || !hazard.used_black_srv_hazard_fallback {
        return Err("RT2D read+write same-stage hazard fallback mismatch".to_string());
    }
    if !di.proxy.post_stage(10) {
        return Err("RT2D PostStage mip rebuild did not fire".to_string());
    }
    di.proxy.post_simulate(10);
    if di.proxy.system_instances_to_proxy_data_rt[&10].multi_gpu_transfers != 1 {
        return Err("RT2D PostSimulate multi-GPU transfer count mismatch".to_string());
    }

    let mut cache = UNDIRenderTargetSimCacheData::default();
    cache.set_pixel_data(
        0,
        [2, 2, 1],
        ENDIRenderTargetPixelFormat::FloatRGBA,
        &[0u8; 32],
    );
    cache.set_pixel_data(
        1,
        [2, 2, 1],
        ENDIRenderTargetPixelFormat::FloatRGBA,
        &[1u8; 32],
    );
    if rt2d::UNiagaraDataInterfaceRenderTarget2D::sim_cache_select_frame(&cache, 0, 1, 0.75)
        != Some(1)
    {
        return Err("RT2D SimCache frame interpolation selection mismatch".to_string());
    }
    Ok(())
}
