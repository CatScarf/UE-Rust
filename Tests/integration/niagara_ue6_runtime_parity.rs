#[path = "niagara_ue6_stateless_and_sequencer_parity.rs"]
mod niagara_ue6_stateless_and_sequencer_parity;
use std::collections::BTreeMap;

use niagara::compiled_data::FNiagaraVariableBase;
use niagara::ndi_render_target_sim_cache_data::{
    ENDIRenderTargetPixelFormat, UNDIRenderTargetSimCacheData,
};
use niagara::niagara_collision_impl::{
    ENiagaraCollisionChannel, FNiagaraLineTraceHit, FNiagaraPhysMaterialSample,
};
use niagara::niagara_data_interface_collision_query_impl as cq_di;
use niagara::niagara_data_interface_curve_base_impl as curve_base;
use niagara::niagara_data_interface_platform_set::FNiagaraPlatformSetMask;
use niagara::niagara_data_interface_render_target2d as rt2d;
use niagara::niagara_data_interface_spline_impl as spline_di;
use niagara::niagara_data_interface_vector_curve_impl as v3_curve;
use niagara::niagara_data_interface_vector2d_curve_impl as v2_curve;
use niagara::niagara_data_interface_vector4_curve_impl as v4_curve;
use niagara::niagara_debug_hud as hud;
use niagara::niagara_effect_type_impl as fx_type;
use niagara::niagara_gpu_profiler::FNiagaraGpuProfiler;
use niagara::niagara_gpu_profiler_interface::{
    FNiagaraGpuProfileEvent, FNiagaraGpuProfilerInterface,
};
use niagara::niagara_user_redirection_parameter_store::FNiagaraUserRedirectionParameterStore;
use ue_core::transform::{FQuat, FTransform};

/// Execute official UE 6 white-box runtime parity contracts for Curves, UserRedirection, Scalability, Spline, CollisionQuery, RT2D, GPUProfiler, and DebugHud.
pub fn run() -> Result<(), String> {
    ue6_curve_lut_optimization_parity()?;
    ue6_user_redirection_parameter_store_parity()?;
    ue6_scalability_two_level_settings_parity()?;
    ue6_spline_and_collision_query_parity()?;
    ue6_render_target_2d_and_gpu_profiler_parity()?;
    niagara_ue6_stateless_and_sequencer_parity::run()?;
    Ok(())
}

/// Port of UE 6 `Niagara.Runtime.DataInterfaces.Curve`: direct vs LUT parity and LUT optimization compression.
fn ue6_curve_lut_optimization_parity() -> Result<(), String> {
    let linear_1_to_3 =
        curve_base::FNiagaraRichCurve::from_linear_points(&[(0.0, 1.0), (1.0, 3.0)]);
    let linear_10_to_20 =
        curve_base::FNiagaraRichCurve::from_linear_points(&[(0.0, 10.0), (1.0, 20.0)]);

    let mut v2 =
        v2_curve::UNiagaraDataInterfaceVector2DCurve::new(linear_1_to_3.clone(), linear_10_to_20);
    let lut_mid = v2.sample_curve(0.5);
    v2.base.use_lut = false;
    let exact_mid = v2.sample_curve(0.5);
    if (exact_mid[0] - 2.0).abs() > 1e-5
        || (exact_mid[1] - 15.0).abs() > 1e-5
        || (lut_mid[0] - exact_mid[0]).abs() > 0.02
        || (lut_mid[1] - exact_mid[1]).abs() > 0.05
    {
        return Err(format!(
            "Vector2DCurve LUT vs exact parity mismatch: lut={lut_mid:?} exact={exact_mid:?}"
        ));
    }

    let mut v3 = v3_curve::UNiagaraDataInterfaceVectorCurve::default();
    v3.sync_curves_to_asset(&v3_curve::FVectorCurveAssetSource::FloatCurve(
        linear_1_to_3.clone(),
    ));
    let mut ox = [0.0f32; 3];
    let mut oy = [0.0f32; 3];
    let mut oz = [0.0f32; 3];
    v3.sample_curve_batch(&[0.0, 0.5, 1.0], &mut ox, &mut oy, &mut oz);
    if (ox[1] - 2.0).abs() > 0.02 || (oy[1] - 2.0).abs() > 0.02 || (oz[2] - 3.0).abs() > 0.02 {
        return Err(format!(
            "VectorCurve batch LUT parity mismatch: ox={ox:?} oy={oy:?} oz={oz:?}"
        ));
    }

    let v4 = v4_curve::UNiagaraDataInterfaceVector4Curve::new(
        linear_1_to_3.clone(),
        linear_1_to_3.clone(),
        linear_1_to_3.clone(),
        linear_1_to_3,
    );
    let s4 = v4.sample_curve(0.5);
    for (idx, val) in s4.iter().enumerate() {
        if (val - 2.0).abs() > 0.02 {
            return Err(format!("Vector4Curve comp {idx} mismatch: {val}"));
        }
    }
    Ok(())
}

/// Port of UE 6 `System.Plugins.Niagara.ParameterStore.*` & `UserRedirection.*` tests.
fn ue6_user_redirection_parameter_store_parity() -> Result<(), String> {
    let test_pos = [1_000_000.0, -2500.5, 42.25];
    let mut store = FNiagaraUserRedirectionParameterStore::default();
    if !store.set_position_parameter_value(test_pos, "Foo", true) {
        return Err("Position SetWithAdd should create parameter".to_string());
    }
    if store.get_position_parameter_value("Foo") != Some(test_pos)
        || store.get_position_parameter_value("User.Foo") != Some(test_pos)
    {
        return Err("Short name and User. namespaced position reads must agree".to_string());
    }

    let mut store_ns = FNiagaraUserRedirectionParameterStore::default();
    store_ns.set_position_parameter_value(test_pos, "User.Bar", true);
    if store_ns.position_parameters.len() != 1
        || store_ns.get_position_parameter_value("Bar") != Some(test_pos)
    {
        return Err(
            "Namespaced position set must not duplicate and must resolve short name".to_string(),
        );
    }

    let pos_var = FNiagaraVariableBase {
        name: "Foo".to_string(),
        type_name: "NiagaraPosition".to_string(),
        ..Default::default()
    };
    store.remove_parameter(&pos_var);
    if store.get_position_parameter_value("Foo").is_some()
        || !store.sanity_check_dangling_redirects().is_empty()
    {
        return Err("RemoveParameter must clear position data and redirects cleanly".to_string());
    }

    let short_float = FNiagaraVariableBase {
        name: "Speed".to_string(),
        type_name: "Float".to_string(),
        ..Default::default()
    };
    store.add_parameter(&short_float, 4.5f32.to_le_bytes().to_vec());
    let mut query = short_float;
    if !store.redirect_user_variable(&mut query)
        || query.name != "User.Speed"
        || !store.sanity_check_dangling_redirects().is_empty()
    {
        return Err("Float short name must redirect cleanly to User.Speed".to_string());
    }
    Ok(())
}

/// Port of UE 6 `Niagara.Runtime.Scalability.Settings`: two-level quality mask selection.
fn ue6_scalability_two_level_settings_parity() -> Result<(), String> {
    let mask_a = 1u32 << 0;
    let mask_b = 1u32 << 1;

    let mut effect_type = fx_type::UNiagaraEffectType {
        name: "NiagaraScalabilityTestEffectType".to_string(),
        update_frequency: fx_type::ENiagaraEffectTypeUpdateFrequency::High,
        ..Default::default()
    };
    effect_type.post_load_init_legacy_significance();
    effect_type.system_scalability_settings.push(
        fx_type::FNiagaraEffectSystemScalabilitySettings {
            platforms: FNiagaraPlatformSetMask {
                quality_level_mask: mask_a,
                device_profile_overrides: Vec::new(),
            },
            cull_by_distance: true,
            max_distance: 1000.0,
            cull_max_instance_count: true,
            max_instances: 3,
            ..Default::default()
        },
    );
    effect_type.system_scalability_settings.push(
        fx_type::FNiagaraEffectSystemScalabilitySettings {
            platforms: FNiagaraPlatformSetMask {
                quality_level_mask: mask_b,
                device_profile_overrides: Vec::new(),
            },
            cull_by_distance: true,
            max_distance: 2000.0,
            cull_max_instance_count: true,
            max_instances: 7,
            ..Default::default()
        },
    );
    effect_type.emitter_scalability_settings.push(
        fx_type::FNiagaraEffectEmitterScalabilitySettings {
            platforms: FNiagaraPlatformSetMask {
                quality_level_mask: mask_a,
                device_profile_overrides: Vec::new(),
            },
            scale_spawn_count: true,
            spawn_count_scale: 0.25,
        },
    );
    effect_type.emitter_scalability_settings.push(
        fx_type::FNiagaraEffectEmitterScalabilitySettings {
            platforms: FNiagaraPlatformSetMask {
                quality_level_mask: mask_b,
                device_profile_overrides: Vec::new(),
            },
            scale_spawn_count: true,
            spawn_count_scale: 0.75,
        },
    );

    let sys_a = effect_type.get_active_system_scalability_settings(0, "Windows");
    let sys_b = effect_type.get_active_system_scalability_settings(1, "Windows");
    let em_a = effect_type.get_active_emitter_scalability_settings(0, "Windows");
    let em_b = effect_type.get_active_emitter_scalability_settings(1, "Windows");
    if (sys_a.max_distance - 1000.0).abs() > 1e-4
        || sys_a.max_instances != 3
        || (sys_b.max_distance - 2000.0).abs() > 1e-4
        || sys_b.max_instances != 7
        || (em_a.spawn_count_scale - 0.25).abs() > 1e-4
        || (em_b.spawn_count_scale - 0.75).abs() > 1e-4
    {
        return Err("Two-level EffectType scalability selection mismatch".to_string());
    }
    Ok(())
}

/// Verify Spline LUT vs exact arc-length parity and CollisionQuery 1-frame async trace pipeline parity.
fn ue6_spline_and_collision_query_parity() -> Result<(), String> {
    let p0 = spline_di::FNiagaraSplineControlPoint {
        in_val: 0.0,
        position: [0.0, 0.0, 0.0],
        arrive_tangent: [100.0, 0.0, 0.0],
        leave_tangent: [100.0, 0.0, 0.0],
        scale: [1.0, 1.0, 1.0],
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
    };
    let p1 = spline_di::FNiagaraSplineControlPoint {
        in_val: 1.0,
        position: [100.0, 0.0, 0.0],
        arrive_tangent: [100.0, 0.0, 0.0],
        leave_tangent: [100.0, 0.0, 0.0],
        scale: [1.0, 1.0, 1.0],
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
    };
    let curves = spline_di::FNiagaraSplineCurves::from_points(vec![p0, p1], 1);
    let mut di = spline_di::UNiagaraDataInterfaceSpline {
        use_lut: true,
        num_lut_steps: 128,
        ..Default::default()
    };
    let mut inst = spline_di::FNdiSplineInstanceData::default();
    di.per_instance_tick(
        1,
        &mut inst,
        Some(77),
        FTransform::identity(),
        Some(&curves),
        true,
    );

    let p_lut = di.sample_position_by_unit_distance(&inst, 0.5, true);
    di.use_lut = false;
    let p_exact = di.sample_position_by_unit_distance(&inst, 0.5, true);
    if (p_exact[0] - 50.0).abs() > 1e-3 || (p_lut[0] - p_exact[0]).abs() > 0.5 {
        return Err(format!(
            "Spline exact vs LUT midpoint mismatch: exact={p_exact:?} lut={p_lut:?}"
        ));
    }

    let cq = cq_di::UNiagaraDataInterfaceCollisionQuery {
        mesh_distance_fields_enabled: true,
    };
    let mut cq_inst = cq.init_per_instance_data(1, [500.0, 0.0, 0.0]);
    let inp = cq_di::FCollisionQueryCpuInput {
        previous_frame_query_id: 0,
        start_pos_sim: [0.0, 0.0, 50.0],
        end_pos_sim: [0.0, 0.0, -50.0],
        trace_channel: ENiagaraCollisionChannel::WorldStatic,
        skip_trace: false,
        trace_complex: true,
    };
    let f1 = cq.perform_query_async_cpu(&mut cq_inst, &[inp]);
    cq.per_instance_tick_post_simulate(&mut cq_inst, |_t, idx| (idx as u64) + 10);
    cq.per_instance_tick(&mut cq_inst, |handle| {
        if handle == 10 {
            Some(vec![FNiagaraLineTraceHit {
                blocking_hit: true,
                start_penetrating: false,
                impact_point: [500.0, 0.0, 0.0],
                impact_normal: [0.0, 0.0, 1.0],
                phys_material: Some(FNiagaraPhysMaterialSample {
                    surface_type: 7,
                    friction: 0.5,
                    restitution: 0.3,
                }),
            }])
        } else {
            None
        }
    });
    let mut inp2 = inp;
    inp2.previous_frame_query_id = f1[0].next_frame_query_id;
    let f2 = cq.perform_query_async_cpu(&mut cq_inst, &[inp2]);
    if !f2[0].collision_valid
        || f2[0].collision_pos_sim[2].abs() > 1e-4
        || f2[0].physical_material_idx != 7
    {
        return Err(format!(
            "CollisionQuery async 1-frame parity mismatch: {f2:?}"
        ));
    }
    Ok(())
}

/// Verify RenderTarget2D hazard fallback + SimCache selection, GPUProfiler ring buffer, and DebugHud filters.
fn ue6_render_target_2d_and_gpu_profiler_parity() -> Result<(), String> {
    let mut di = rt2d::UNiagaraDataInterfaceRenderTarget2D {
        size: [64, 64],
        mip_map_generation: rt2d::ENiagaraRt2DMipMapGeneration::PostStage,
        ..Default::default()
    };
    let mut inst = di.init_per_instance_data();
    di.per_instance_tick_post_simulate(99, &mut inst);
    let binding = di.set_shader_parameters(99, true, true);
    if !binding.rw_texture_bound || !binding.used_black_srv_hazard_fallback {
        return Err("RT2D same-stage read+write hazard fallback failed".to_string());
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
    if rt2d::UNiagaraDataInterfaceRenderTarget2D::sim_cache_select_frame(&cache, 0, 1, 0.49)
        != Some(0)
        || rt2d::UNiagaraDataInterfaceRenderTarget2D::sim_cache_select_frame(&cache, 0, 1, 0.50)
            != Some(1)
    {
        return Err("RT2D SimCache 0.5 interpolation threshold mismatch".to_string());
    }

    let mut iface = FNiagaraGpuProfilerInterface::default();
    let mut listener = iface.create_listener();
    listener.set_enabled(true);
    let mut profiler = FNiagaraGpuProfiler::new(1);
    let mut times = BTreeMap::new();
    profiler.begin_frame(&mut iface, |q| times.get(&q).copied());
    let ev = FNiagaraGpuProfileEvent::for_sim_stage(Some(10), Some(20), "Update", true, true);
    let q = profiler.allocate_dispatch_queries(ev);
    let end_q = profiler
        .end_frame()
        .ok_or_else(|| "GPUProfiler end_frame returned None".to_string())?;
    if let (Some(s_id), Some(e_id)) = (q.start_query_id, q.end_query_id) {
        times.insert(s_id, 100);
        times.insert(e_id, 350);
    }
    times.insert(end_q, 400);
    let processed = profiler.begin_frame(&mut iface, |qid| times.get(&qid).copied());
    if processed != 1
        || iface.posted_frames.len() != 1
        || iface.posted_frames[0].total_duration_microseconds != 250
    {
        return Err("GPUProfiler ring buffer completion parity mismatch".to_string());
    }

    let mut debug_hud = hud::FNiagaraDebugHud::default();
    let _ = debug_hud.execute_console_args(&["SystemFilter=NS_Sparks*"]);
    let ok_sys = hud::FDebugHudSystemSummary {
        system_name: "NS_Sparks_Burst".to_string(),
        ..Default::default()
    };
    let no_sys = hud::FDebugHudSystemSummary {
        system_name: "NS_Smoke".to_string(),
        ..Default::default()
    };
    if !debug_hud.passes_filters(&ok_sys) || debug_hud.passes_filters(&no_sys) {
        return Err("DebugHud wildcard system filter parity mismatch".to_string());
    }
    Ok(())
}
