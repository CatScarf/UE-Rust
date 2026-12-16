#[path = "niagara_ue6_automation_parity.rs"]
mod niagara_ue6_automation_parity;
use crate::integration::sim_oracle;
use niagara::compiled_data as compiled;
use niagara::curl_noise::FNiagaraDataInterfaceCurlNoise;
use niagara::curve::UNiagaraDataInterfaceCurve;
use niagara::data_set_accessor::{load_half, store_half};
use niagara::dataset::FNiagaraDataSet;
use niagara::gpu_sort_info::{ENiagaraSortMode, FNiagaraGPUSortInfo};
use niagara::mesh_props::{ENiagaraMeshVFLayout, UNiagaraMeshRendererProperties};
use niagara::niagara_collision as col;
use niagara::niagara_data_interface_collision_query as cq_di;
use niagara::niagara_data_interface_render_target_2d as rt2d_di;
use niagara::niagara_data_interface_spline as spline_mod;
use niagara::niagara_data_interface_texture as tex_di;
use niagara::niagara_data_interface_vector_curve::FCurveKey;
use niagara::niagara_data_interface_vector4_curve::UNiagaraDataInterfaceVector4Curve;
use niagara::niagara_effect_type as effect_type;
use niagara::niagara_light_renderer_properties as light_props;
use niagara::niagara_renderer_lights as lights;
use niagara::niagara_system_simulation as sim;
use niagara::renderer::FNiagaraRenderer;
use niagara::renderer_properties as rprops;
use niagara::ribbon_props::{
    ENiagaraRibbonShapeMode, ENiagaraRibbonVFLayout, UNiagaraRibbonRendererProperties,
};
use niagara::ribbons::{
    FNiagaraRendererRibbons, FNiagaraRibbonShapeGeometryData, FNiagaraRibbonShapePoint,
};
use niagara::simplex_noise::{jacobian_simplex_alu, simplex_noise_offset_from_seed};
use niagara::sprite_props::{ENiagaraSpriteVFLayout, UNiagaraSpriteRendererProperties};
use niagara::vector_vm::FVectorVMRandomStream;
use std::sync::Arc;
use ue_core::transform::{FQuat, FTransform};

/// Build the white-box Niagara values compared against the external oracle.
fn whitebox_entries() -> Vec<(&'static str, Vec<u32>)> {
    let offset = simplex_noise_offset_from_seed(0);
    let offset_words = offset.iter().map(|value| value.to_bits()).collect();
    let jacobian = jacobian_simplex_alu([0.37, 0.11, 0.73]);
    let mut jacobian_words = Vec::with_capacity(12);
    for row in 0..3 {
        for column in 0..4 {
            jacobian_words.push(jacobian.element(row, column).to_bits());
        }
    }
    let mut curl_noise = FNiagaraDataInterfaceCurlNoise::new();
    curl_noise.set_seed(7);
    let sample = curl_noise.sample_field([0.37, 0.11, 0.73]);
    let sample_words = sample.iter().map(|value| value.to_bits()).collect();
    let mut stream = FVectorVMRandomStream::new(1234);
    let stream_words = (0..4).map(|_| stream.get_fraction().to_bits()).collect();
    vec![
        ("simplex_offset_seed0", offset_words),
        ("jacobian_point_037_011_073", jacobian_words),
        ("curl_noise_seed7_point_037_011_073", sample_words),
        ("random_stream_1234", stream_words),
    ]
}

/// Verify curve optimization and cubic Hermite spline evaluation against UE6 closed-form expectations.
fn curve_and_spline_ue6_parity() -> Result<(), String> {
    let mut curve = UNiagaraDataInterfaceCurve::new();
    curve.curve.keys = vec![
        FCurveKey {
            time: 0.5,
            value: 2.0,
        },
        FCurveKey {
            time: 2.5,
            value: 14.0,
        },
    ];
    curve.update_lut();
    if (curve.sample_curve_internal(0.0) - 2.0).abs() > 0.015
        || (curve.sample_curve_internal(1.5) - 8.0).abs() > 0.015
        || (curve.sample_curve_internal(4.0) - 14.0).abs() > 0.015
    {
        return Err("Curve LUT domain clamping or linear evaluation mismatch".into());
    }

    let mut rgba = UNiagaraDataInterfaceVector4Curve::new();
    rgba.base.b_use_lut = false;
    rgba.x_curve.keys = vec![
        FCurveKey {
            time: 0.0,
            value: 1.0,
        },
        FCurveKey {
            time: 1.0,
            value: 0.0,
        },
    ];
    rgba.w_curve.keys = vec![
        FCurveKey {
            time: 0.0,
            value: 0.25,
        },
        FCurveKey {
            time: 1.0,
            value: 0.75,
        },
    ];
    let c = rgba.sample_curve_internal(0.25);
    if (c[0] - 0.75).abs() > 1.0e-5 || (c[3] - 0.375).abs() > 1.0e-5 {
        return Err("Vector4 curve direct sampling diverged from expected interpolation".into());
    }

    let mut curves = spline_mod::FSplineCurves::default();
    curves.position.points = vec![
        spline_mod::FInterpCurvePointVector {
            in_val: 0.0,
            out_val: [0.0, 0.0, 0.0],
            arrive_tangent: [0.0, 0.0, 0.0],
            leave_tangent: [0.0, 100.0, 0.0],
            interp_mode: spline_mod::EInterpCurveMode::CurveUser,
        },
        spline_mod::FInterpCurvePointVector {
            in_val: 1.0,
            out_val: [100.0, 0.0, 0.0],
            arrive_tangent: [0.0, -100.0, 0.0],
            leave_tangent: [0.0, 0.0, 0.0],
            interp_mode: spline_mod::EInterpCurveMode::CurveUser,
        },
    ];
    curves.update_spline(32);
    let mid = curves.position.eval(0.5, [0.0; 3]);
    let mid_deriv = curves.position.eval_derivative(0.5, [0.0; 3]);
    if (mid[0] - 50.0).abs() > 1.0e-6 || (mid[1] - 25.0).abs() > 1.0e-6 {
        return Err(format!("Hermite spline midpoint mismatch: {mid:?}"));
    }
    if (mid_deriv[0] - 150.0).abs() > 1.0e-6 || mid_deriv[1].abs() > 1.0e-6 {
        return Err(format!("Hermite spline derivative mismatch: {mid_deriv:?}"));
    }
    let mut inst = spline_mod::FNDISplineInstanceData::default();
    inst.set_spline(curves, FTransform::identity(), true, 129);
    let len = inst.get_spline_length(false);
    let p_direct = inst.get_location_at_distance_along_spline(
        len * 0.5,
        spline_mod::ESplineCoordinateSpace::Local,
        false,
    );
    let p_lut = inst.get_location_at_distance_along_spline(
        len * 0.5,
        spline_mod::ESplineCoordinateSpace::Local,
        true,
    );
    if (p_direct[0] - p_lut[0]).abs() > 0.5 || (p_direct[1] - p_lut[1]).abs() > 0.5 {
        return Err("Spline LUT vs direct evaluation diverged beyond reparam tolerance".into());
    }
    Ok(())
}

/// Verify UE6 effect type culling, light renderer scaling, and system simulation state synchronization.
fn effect_type_and_lights_parity() -> Result<(), String> {
    let mut et = effect_type::UNiagaraEffectType {
        cull_reaction: effect_type::ENiagaraCullReaction::DeactivateImmediate,
        significance_handler: effect_type::ENiagaraSignificanceHandler::Age,
        ..Default::default()
    };
    let sys_settings = effect_type::FNiagaraSystemScalabilitySettings {
        b_cull_by_distance: true,
        max_distance: 100.0,
        b_cull_max_instance_count: true,
        max_instances: 1,
        ..Default::default()
    };
    et.system_scalability_settings.push(sys_settings);

    let local_exempt = effect_type::FNiagaraScalabilityManagedEntry {
        lod_distance: 5000.0,
        is_local_player_owned: true,
        age: 1.0,
        ..Default::default()
    };
    if et.evaluate_culling(&local_exempt, 10, 1.0).b_culled {
        return Err("Local player owned Niagara instance should resist culling by default".into());
    }

    let props = light_props::UNiagaraLightRendererProperties {
        b_alpha_scales_brightness: true,
        b_use_inverse_squared_falloff: true,
        default_exponent: 4.0,
        color_add: [0.1, 0.2, 0.3],
        radius_owner_scale_mode: light_props::ENiagaraLightRadiusOwnerScaleMode::AverageXY,
        ..Default::default()
    };
    let owner = FTransform {
        rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
        translation: [10.0, 0.0, 0.0],
        scale: [2.0, 4.0, 10.0],
    };
    let mut renderer = lights::FNiagaraRendererLights::new();
    let particles = [niagara::FParticle {
        id: 0,
        age: 0.1,
        lifetime: 1.0,
        position: [1.0, 2.0, 3.0],
        velocity: [0.0; 3],
        color: [0.5, 0.5, 0.5, 0.5],
        size: [1.0, 1.0],
        rotation: 0.0,
        velocity_aligned: false,
        atlas: [0, 0],
        sub_image: 0.0,
        dynamic: [0.0; 4],
        game_time: 0.1,
    }];
    renderer.dynamic_data_render =
        renderer.generate_from_particles(&props, &particles, owner, 0.0, 1);
    let mut light_out = lights::FSimpleLightArray::default();
    renderer.gather_simple_lights(&mut light_out);
    let entry = light_out
        .instance_data
        .first()
        .ok_or("Missing generated simple light entry")?;
    if entry.exponent != 0.0
        || (entry.radius - 300.0).abs() > 1.0e-3
        || (entry.color[0] - 0.35).abs() > 1.0e-5
    {
        return Err(
            "Light renderer falloff, radius owner scale, or alpha brightness mismatch".into(),
        );
    }

    let mut sys = niagara::UNiagaraSystem::empty();
    sys.effect_type = Some(et);
    let mut sim_inst = sim::FNiagaraSystemSimulation::new(Arc::new(sys), false);
    sim_inst.fixed_tick.b_has_fixed_tick_delta = true;
    sim_inst.fixed_tick.fixed_tick_delta_time = 0.02;
    let key = sim_inst.add_system_instance(niagara::FNiagaraSystemInstance::new(
        sim_inst.system.clone(),
        FTransform::identity(),
        true,
        false,
    ))?;
    sim_inst.spawn_game_thread(0.0)?;
    sim_inst.tick_game_thread(0.015)?;
    sim_inst.tick_game_thread(0.015)?;
    let age = sim_inst
        .get_instance_slot(key)
        .ok_or("Missing simulated instance slot")?
        .age;
    if (age - 0.02).abs() > 1.0e-5 {
        return Err(format!(
            "Fixed tick remainder carry-over expected 0.02s age, got {age}"
        ));
    }
    Ok(())
}

/// Verify CollisionQuery double-buffering/LWC, Texture mip sizing, and RenderTarget2D UAV remap parity.
fn collision_texture_and_rt_parity() -> Result<(), String> {
    let world = Arc::new(col::FNiagaraSceneCollisionWorld {
        boxes: vec![col::FNiagaraCollisionBox {
            min: [990.0, -10.0, 0.0],
            max: [1010.0, 10.0, 5.0],
            channel_mask: 0,
            friction: 0.4,
            restitution: 0.6,
            physical_material_idx: 2,
        }],
    });
    let di = cq_di::UNiagaraDataInterfaceCollisionQuery::new();
    let mut inst = di.init_per_instance_data(1, [1000.0, 0.0, 0.0], Some(world));
    assert_eq!(
        inst.collision_batch
            .submit_query([0.0; 3], [0.0; 3], 0, false),
        -1
    );
    let (ok, hit) = cq_di::UNiagaraDataInterfaceCollisionQuery::perform_query_sync_cpu(
        &inst,
        [0.0, 0.0, 20.0],
        [0.0, 0.0, -5.0],
        0,
        false,
        false,
    );
    assert!(ok);
    let sim_hit = inst.convert_world_pos_to_sim(hit.collision_pos);
    assert!(sim_hit[0].abs() < 1.0e-5 && (sim_hit[2] - 5.0).abs() < 1.0e-5);

    inst.collision_batch.init(2, None);
    let tid = inst
        .collision_batch
        .submit_query([0.0, 0.0, 20.0], [0.0, 0.0, -5.0], 0, false);
    assert_eq!(tid, 0);
    assert_eq!(inst.collision_batch.get_write_buffer_idx(), 0);
    di.per_instance_tick_post_simulate(&mut inst, 0.016);
    assert_eq!(inst.collision_batch.get_write_buffer_idx(), 1);
    assert_eq!(inst.collision_batch.get_read_buffer_idx(), 0);

    let mut tex = tex_di::FNiagaraTextureResource::new(8, 4, [0.25, 0.5, 0.75, 1.0]);
    tex.mip_levels.push(vec![[0.5; 4]; 4 * 2]);
    let mut tex_di_obj = tex_di::UNiagaraDataInterfaceTexture::new();
    tex_di_obj.set_texture(Some(Arc::new(tex)));
    let mut tex_inst = tex_di_obj.init_per_instance_data();
    assert_eq!(
        tex_di::UNiagaraDataInterfaceTexture::get_texture_dimensions(&tex_inst, 2),
        [2.0, 1.0]
    );
    assert_eq!(
        tex_di::UNiagaraDataInterfaceTexture::get_num_mip_levels(&tex_inst),
        2
    );
    let rt_snap = tex_di_obj.per_instance_tick(&mut tex_inst, None);
    assert!(rt_snap.has_valid_resource && rt_snap.texture_size == [8, 4]);

    assert_eq!(
        rt2d_di::get_render_target_format(
            true,
            rt2d_di::ETextureRenderTargetFormat::RGBA8,
            rt2d_di::ETextureRenderTargetFormat::RGBA16f,
        ),
        Some(rt2d_di::ETextureRenderTargetFormat::RGBA16f)
    );
    let mut rt_di = rt2d_di::UNiagaraDataInterfaceRenderTarget2D::new();
    rt_di.size = [4, 4];
    rt_di.mip_map_generation = rt2d_di::ENiagaraMipMapGeneration::PostSimulate;
    let mut rt_inst = rt_di.init_per_instance_data()?;
    rt_inst.set_render_target_value(true, 0, 0, [1.0, 0.0, 0.0, 1.0]);
    rt_inst.set_render_target_value(true, 1, 0, [0.0, 1.0, 0.0, 1.0]);
    di_tick_rt(&rt_di, &mut rt_inst);
    assert_eq!(
        rt_inst.load_render_target_value(0, 0, 1),
        [0.25, 0.25, 0.0, 0.5]
    );
    Ok(())
}

/// Helper invoking post-simulate render target mip rebuild.
fn di_tick_rt(
    rt_di: &rt2d_di::UNiagaraDataInterfaceRenderTarget2D,
    rt_inst: &mut rt2d_di::FRenderTarget2DRWInstanceData,
) {
    rt_di.per_instance_tick_post_simulate(rt_inst);
}

/// Helper asserting two 2D vectors match within `1e-4` tolerance.
fn assert_vec2_near(actual: [f32; 2], expected: [f32; 2], label: &str) {
    assert!(
        (actual[0] - expected[0]).abs() <= 1.0e-4 && (actual[1] - expected[1]).abs() <= 1.0e-4,
        "{label}: expected {expected:?}, got {actual:?}"
    );
}

/// Build the interleaved float/half/int32 fixture matching `NiagaraRendererLayoutTests.cpp`.
fn layout_fixture_vars() -> Vec<compiled::FNiagaraVariableBase> {
    let f = |name: &str, ty: &str, count: u32| compiled::FNiagaraVariableBase {
        name: name.to_string(),
        type_name: ty.to_string(),
        layout_info: compiled::FNiagaraTypeLayoutInfo {
            float_components: count,
            ..Default::default()
        },
    };
    let h = |name: &str, ty: &str, count: u32| compiled::FNiagaraVariableBase {
        name: name.to_string(),
        type_name: ty.to_string(),
        layout_info: compiled::FNiagaraTypeLayoutInfo {
            half_components: count,
            ..Default::default()
        },
    };
    let i = |name: &str| compiled::FNiagaraVariableBase {
        name: name.to_string(),
        type_name: "int32".to_string(),
        layout_info: compiled::FNiagaraTypeLayoutInfo {
            int32_components: 1,
            ..Default::default()
        },
    };
    vec![
        f("Age", "float", 1),
        i("UniqueID"),
        f("Position", "Position", 3),
        h("Color", "HalfVec4", 4),
        f("SpriteSize", "Vector2D", 2),
        h("Velocity", "HalfVec3", 3),
        i("VisibilityTag"),
        f("NormalizedAge", "float", 1),
        f("Scale", "Vector", 3),
        h("RibbonWidth", "Half", 1),
        f("LightRadius", "float", 1),
    ]
}

/// Build compiled layout metadata from variable specs.
fn make_compiled(
    vars: Vec<compiled::FNiagaraVariableBase>,
    sim_target: compiled::ENiagaraSimTarget,
) -> compiled::FNiagaraDataSetCompiledData {
    let mut cd = compiled::FNiagaraDataSetCompiledData::new();
    cd.variables = vars;
    cd.sim_target = sim_target;
    cd.build_layout();
    cd
}

/// Assert slot metadata against expected UE 6 dataset offset, count, and half flag.
fn assert_slot(
    info: &rprops::FNiagaraRendererVariableInfo,
    offset: i32,
    comps: i32,
    b_half: bool,
    label: &str,
) {
    assert_eq!(info.get_raw_dataset_offset(), offset, "{label} offset");
    assert_eq!(info.get_num_components(), comps, "{label} comps");
    assert_eq!(info.is_half_type(), b_half, "{label} half");
    let enc = if b_half {
        (offset as u32 | (1u32 << 31)) as i32
    } else {
        offset
    };
    assert_eq!(info.get_encoded_dataset_offset(), enc, "{label} encoded");
}

/// Assert an unbound VF variable slot matches `INDEX_NONE` semantics.
fn assert_invalid_slot(info: &rprops::FNiagaraRendererVariableInfo, label: &str) {
    assert_eq!(info.get_raw_dataset_offset(), -1, "{label} raw ds");
    assert_eq!(info.get_raw_gpu_offset(), -1, "{label} raw gpu");
    assert_eq!(info.get_num_components(), 0, "{label} comps");
}

/// Write one float scalar into a Niagara dataset buffer component and instance slot.
fn set_buf_float(
    buf: &mut niagara::dataset::FNiagaraDataBuffer,
    comp: usize,
    inst: usize,
    val: f32,
) -> Result<(), String> {
    let slice = buf
        .get_float_component_mut(comp)
        .ok_or_else(|| format!("Missing float component {comp}"))?;
    let slot = slice
        .get_mut(inst)
        .ok_or_else(|| format!("Float instance {inst} out of bounds"))?;
    *slot = val.to_bits();
    Ok(())
}

/// Write one half scalar encoded in bits into a Niagara dataset buffer component and instance slot.
fn set_buf_half(
    buf: &mut niagara::dataset::FNiagaraDataBuffer,
    comp: usize,
    inst: usize,
    val: f32,
) -> Result<(), String> {
    let slice = buf
        .get_half_component_mut(comp)
        .ok_or_else(|| format!("Missing half component {comp}"))?;
    let slot = slice
        .get_mut(inst)
        .ok_or_else(|| format!("Half instance {inst} out of bounds"))?;
    *slot = u32::from(store_half(val));
    Ok(())
}

/// Write one signed int32 scalar into a Niagara dataset buffer component and instance slot.
fn set_buf_int32(
    buf: &mut niagara::dataset::FNiagaraDataBuffer,
    comp: usize,
    inst: usize,
    val: i32,
) -> Result<(), String> {
    let slice = buf
        .get_int32_component_mut(comp)
        .ok_or_else(|| format!("Missing int32 component {comp}"))?;
    let slot = slice
        .get_mut(inst)
        .ok_or_else(|| format!("Int32 instance {inst} out of bounds"))?;
    *slot = val as u32;
    Ok(())
}

/// Verify UE 6 `FNiagaraRendererLayout` and `UNiagara*RendererProperties::CacheFromCompiledData`.
fn renderer_layout_and_cache_ue6_parity() -> Result<(), String> {
    let cd = make_compiled(layout_fixture_vars(), compiled::ENiagaraSimTarget::CPUSim);
    let mut layout = rprops::FNiagaraRendererLayout::default();
    layout.initialize(5);
    assert!(layout.set_variable(Some(&cd), &layout_fixture_vars()[2], 0));
    assert!(layout.set_variable(Some(&cd), &layout_fixture_vars()[4], 1));
    assert!(layout.set_variable(Some(&cd), &layout_fixture_vars()[7], 2));
    assert!(layout.set_variable(Some(&cd), &layout_fixture_vars()[7], 3));
    assert!(layout.set_variable(Some(&cd), &layout_fixture_vars()[3], 4));
    let slots = layout.get_vf_variables_gt();
    assert!(slots[0].should_upload() && slots[1].should_upload() && slots[2].should_upload());
    assert!(!slots[3].should_upload());
    assert_eq!(slots[3].get_raw_gpu_offset(), slots[2].get_raw_gpu_offset());
    assert_eq!(slots[4].get_raw_gpu_offset(), 0);
    assert_slot(&slots[4], 0, 4, true, "Half Color");

    let mut missing_layout = rprops::FNiagaraRendererLayout::default();
    missing_layout.initialize(1);
    let missing_var = compiled::FNiagaraVariableBase {
        name: "SpriteRotation".to_string(),
        type_name: "float".to_string(),
        layout_info: compiled::FNiagaraTypeLayoutInfo {
            float_components: 1,
            ..Default::default()
        },
    };
    assert!(!missing_layout.set_variable(Some(&cd), &missing_var, 0));
    assert_invalid_slot(
        &missing_layout.get_vf_variables_gt()[0],
        "Missing SpriteRotation",
    );
    assert!(!missing_layout.set_variable(None, &layout_fixture_vars()[2], 0));

    let gpu_cd = make_compiled(
        layout_fixture_vars(),
        compiled::ENiagaraSimTarget::GPUComputeSim,
    );
    let mut gpu_layout = rprops::FNiagaraRendererLayout::default();
    gpu_layout.initialize(2);
    gpu_layout.set_variable(Some(&gpu_cd), &layout_fixture_vars()[7], 0);
    gpu_layout.set_variable(Some(&gpu_cd), &layout_fixture_vars()[5], 1);
    let gpu_slots = gpu_layout.get_vf_variables_gt();
    assert_eq!(gpu_slots[0].get_raw_gpu_offset(), 6);
    assert_eq!(gpu_slots[1].get_raw_gpu_offset(), 4);
    assert_eq!(gpu_slots[1].get_gpu_offset(), (4u32 | (1u32 << 31)) as i32);

    let mut sprite_props = UNiagaraSpriteRendererProperties {
        motion_vector_setting: rprops::ENiagaraRendererMotionVectorSetting::Approximate,
        ..UNiagaraSpriteRendererProperties::default()
    };
    sprite_props.cache_from_compiled_data(Some(&cd));
    let s_with = sprite_props
        .renderer_layout_with_custom_sort
        .get_vf_variables_gt();
    let s_wo = sprite_props
        .renderer_layout_without_custom_sort
        .get_vf_variables_gt();
    assert_eq!(s_with.len(), ENiagaraSpriteVFLayout::NUM_DEFAULT);
    assert_slot(
        &s_with[ENiagaraSpriteVFLayout::POSITION],
        1,
        3,
        false,
        "Sprite Pos",
    );
    assert_slot(
        &s_with[ENiagaraSpriteVFLayout::COLOR],
        0,
        4,
        true,
        "Sprite Color",
    );
    assert_slot(
        &s_with[ENiagaraSpriteVFLayout::VELOCITY],
        4,
        3,
        true,
        "Sprite Vel",
    );
    assert_slot(
        &s_with[ENiagaraSpriteVFLayout::SIZE],
        4,
        2,
        false,
        "Sprite Size",
    );
    assert_slot(
        &s_with[ENiagaraSpriteVFLayout::CUSTOM_SORTING],
        0,
        1,
        false,
        "Sprite Sort",
    );
    assert_invalid_slot(&s_with[ENiagaraSpriteVFLayout::ROTATION], "Sprite Rot");
    assert_invalid_slot(
        &s_wo[ENiagaraSpriteVFLayout::CUSTOM_SORTING],
        "Sprite NoSort",
    );

    let mut mesh_props = UNiagaraMeshRendererProperties {
        motion_vector_setting: rprops::ENiagaraRendererMotionVectorSetting::Approximate,
        ..UNiagaraMeshRendererProperties::default()
    };
    mesh_props.cache_from_compiled_data(Some(&cd));
    let m_with = mesh_props
        .renderer_layout_with_custom_sorting
        .get_vf_variables_gt();
    let m_wo = mesh_props
        .renderer_layout_without_custom_sorting
        .get_vf_variables_gt();
    assert_eq!(m_with.len(), ENiagaraMeshVFLayout::NUM_DEFAULT);
    assert_slot(
        &m_with[ENiagaraMeshVFLayout::SCALE],
        7,
        3,
        false,
        "Mesh Scale",
    );
    assert_slot(
        &m_with[ENiagaraMeshVFLayout::CUSTOM_SORTING],
        0,
        1,
        false,
        "Mesh Sort",
    );
    assert_invalid_slot(&m_wo[ENiagaraMeshVFLayout::CUSTOM_SORTING], "Mesh NoSort");

    let mut rib_props = UNiagaraRibbonRendererProperties::default();
    rib_props.cache_from_compiled_data(Some(&cd));
    let r_slots = rib_props.renderer_layout.get_vf_variables_gt();
    assert_eq!(r_slots.len(), ENiagaraRibbonVFLayout::NUM);
    assert_slot(
        &r_slots[ENiagaraRibbonVFLayout::WIDTH],
        7,
        1,
        true,
        "Ribbon Width",
    );
    assert_invalid_slot(&r_slots[ENiagaraRibbonVFLayout::TWIST], "Ribbon Twist");

    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(Arc::new(cd.clone())), 2);
    ds.begin_simulate(true)?;
    ds.allocate(2, false)?;
    if let Some(buf) = ds.get_destination_data_mut() {
        buf.set_num_instances(2);
        for i in 0..2usize {
            let base = 10.0 * (i + 1) as f32;
            for c in 0..3 {
                set_buf_float(buf, 1 + c, i, base + c as f32)?;
            }
            for c in 0..4 {
                set_buf_half(buf, c, i, 0.25 * (c + i) as f32)?;
            }
            set_buf_float(buf, 10, i, base + 5.0)?;
            set_buf_int32(buf, 1, i, 7 + i as i32)?;
        }
    }
    ds.end_simulate(true)?;
    let mut light_p = light_props::UNiagaraLightRendererProperties::default();
    light_p.cache_from_compiled_data(Some(&cd));
    assert!(light_p.position_data_set_accessor.is_valid());
    assert!(light_p.color_data_set_accessor.is_valid());
    assert!(light_p.radius_data_set_accessor.is_valid());
    assert!(light_p.renderer_visibility_tag_accessor.is_valid());
    assert!(!light_p.exponent_data_set_accessor.is_valid());
    let buf = ds.get_current_data().ok_or("Missing light buffer")?;
    let col_r = light_p.color_data_set_accessor.get_reader(Some(buf));
    let rad_r = light_p.radius_data_set_accessor.get_reader(Some(buf));
    let vis_r = light_p
        .renderer_visibility_tag_accessor
        .get_reader(Some(buf));
    assert_eq!(col_r.get(1), Some([0.25, 0.5, 0.75, 1.0]));
    assert_eq!(rad_r.get(1), Some(25.0));
    assert_eq!(vis_r.get(1), Some(8));
    Ok(())
}

/// Verify UE 6 `FNiagaraRenderer::SortAndCullIndices` comparison and radix paths.
fn renderer_sort_and_cull_ue6_parity() -> Result<(), String> {
    let f = |name: &str, ty: &str, count: u32| compiled::FNiagaraVariableBase {
        name: name.to_string(),
        type_name: ty.to_string(),
        layout_info: compiled::FNiagaraTypeLayoutInfo {
            float_components: count,
            ..Default::default()
        },
    };
    let vars = vec![
        f("Position", "Position", 3),
        compiled::FNiagaraVariableBase {
            name: "VisTag".to_string(),
            type_name: "int32".to_string(),
            layout_info: compiled::FNiagaraTypeLayoutInfo {
                int32_components: 1,
                ..Default::default()
            },
        },
        f("CustomKey", "float", 1),
        compiled::FNiagaraVariableBase {
            name: "HalfKey".to_string(),
            type_name: "Half".to_string(),
            layout_info: compiled::FNiagaraTypeLayoutInfo {
                half_components: 1,
                ..Default::default()
            },
        },
        compiled::FNiagaraVariableBase {
            name: "MeshIndex".to_string(),
            type_name: "int32".to_string(),
            layout_info: compiled::FNiagaraTypeLayoutInfo {
                int32_components: 1,
                ..Default::default()
            },
        },
    ];
    let cd = make_compiled(vars, compiled::ENiagaraSimTarget::CPUSim);
    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(Arc::new(cd)), 2);
    ds.begin_simulate(true)?;
    ds.allocate(8, false)?;
    let positions = [
        [5.0, 0.0, 0.0],
        [1.0, 10.0, 0.0],
        [7.0, 0.0, 0.0],
        [3.0, 0.0, 1.0],
        [8.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [6.0, 0.0, 0.0],
        [4.0, 1.0, 0.0],
    ];
    let custom_keys = [0.5f32, -2.0, 3.0, 1.0, -1.0, 2.5, 0.0, 4.0];
    let vis_tags = [1i32, 0, 1, 1, 0, 1, 1, 0];
    let mesh_indices = [0i32, 2, 2, 1, 2, 0, 2, 2];
    if let Some(buf) = ds.get_destination_data_mut() {
        buf.set_num_instances(8);
        for (i, pos) in positions.iter().enumerate() {
            for (c, &val) in pos.iter().enumerate() {
                set_buf_float(buf, c, i, val)?;
            }
            set_buf_float(buf, 3, i, custom_keys[i])?;
            set_buf_half(buf, 0, i, custom_keys[i])?;
            set_buf_int32(buf, 0, i, vis_tags[i])?;
            set_buf_int32(buf, 1, i, mesh_indices[i])?;
        }
    }
    ds.end_simulate(true)?;
    let buf = ds.get_current_data().ok_or("Missing sort buffer")?;

    for threshold in [-1i32, 0i32] {
        let mut info = FNiagaraGPUSortInfo {
            particle_count: 8,
            sort_mode: ENiagaraSortMode::ViewDepth,
            sort_attribute_offset: 0,
            view_direction: [1.0, 0.0, 0.0],
            ..FNiagaraGPUSortInfo::default()
        };
        assert_eq!(
            FNiagaraRenderer::sort_and_cull_indices(&info, buf, threshold),
            [4, 2, 6, 0, 7, 3, 5, 1]
        );
        info.sort_mode = ENiagaraSortMode::ViewDistance;
        assert_eq!(
            FNiagaraRenderer::sort_and_cull_indices(&info, buf, threshold),
            [1, 4, 2, 6, 0, 7, 3, 5]
        );
        info.sort_mode = ENiagaraSortMode::CustomAscending;
        info.sort_attribute_offset = 3;
        assert_eq!(
            FNiagaraRenderer::sort_and_cull_indices(&info, buf, threshold),
            [1, 4, 6, 0, 3, 5, 2, 7]
        );
        info.sort_mode = ENiagaraSortMode::CustomDecending;
        assert_eq!(
            FNiagaraRenderer::sort_and_cull_indices(&info, buf, threshold),
            [7, 2, 5, 3, 0, 6, 4, 1]
        );

        let half_offset = (1u32 << 31) as i32;
        info.sort_attribute_offset = half_offset;
        info.sort_mode = ENiagaraSortMode::CustomAscending;
        assert_eq!(
            FNiagaraRenderer::sort_and_cull_indices(&info, buf, threshold),
            [1, 4, 6, 0, 3, 5, 2, 7]
        );
        info.sort_mode = ENiagaraSortMode::CustomDecending;
        assert_eq!(
            FNiagaraRenderer::sort_and_cull_indices(&info, buf, threshold),
            [7, 2, 5, 3, 0, 6, 4, 1]
        );

        info.sort_mode = ENiagaraSortMode::CustomAscending;
        info.sort_attribute_offset = 3;
        info.b_enable_culling = true;
        info.renderer_vis_tag_attribute_offset = 0;
        info.renderer_visibility = 1;
        assert_eq!(
            FNiagaraRenderer::sort_and_cull_indices(&info, buf, threshold),
            [6, 0, 3, 5, 2]
        );
    }

    let mut cull_only = FNiagaraGPUSortInfo {
        particle_count: 8,
        b_enable_culling: true,
        renderer_vis_tag_attribute_offset: 0,
        renderer_visibility: 1,
        ..FNiagaraGPUSortInfo::default()
    };
    assert_eq!(
        FNiagaraRenderer::sort_and_cull_indices(&cull_only, buf, 400),
        [0, 2, 3, 5, 6]
    );
    cull_only.renderer_visibility = 7;
    assert!(FNiagaraRenderer::sort_and_cull_indices(&cull_only, buf, 400).is_empty());
    cull_only.renderer_visibility = 1;
    cull_only.mesh_index_attribute_offset = 1;
    cull_only.mesh_index = 2;
    assert_eq!(
        FNiagaraRenderer::sort_and_cull_indices(&cull_only, buf, 400),
        [2, 6]
    );
    Ok(())
}

/// Verify UE 6 `NiagaraRibbonShapeTests.cpp` Plane, MultiPlane, Tube, and Custom cross-sections.
fn ribbon_shape_ue6_parity() {
    let mut plane = FNiagaraRibbonShapeGeometryData::default();
    FNiagaraRendererRibbons::generate_shape_state_plane(&mut plane, 4, true);
    assert_eq!(plane.shape, ENiagaraRibbonShapeMode::Plane);
    assert!(!plane.b_disable_backface_culling);
    assert_eq!(plane.num_vertices_in_slice, 5);
    assert_eq!(plane.triangles_per_segment, 8);
    assert_eq!(
        plane.slice_triangle_to_vertex_ids.as_slice(),
        [0, 1, 1, 2, 2, 3, 3, 4]
    );
    assert_vec2_near(
        plane.slice_vertex_data[1].position,
        [-0.25, 0.0],
        "Plane v1",
    );
    assert_vec2_near(plane.slice_vertex_data[1].normal, [0.0, 1.0], "Plane n1");

    let mut multi = FNiagaraRibbonShapeGeometryData::default();
    FNiagaraRendererRibbons::generate_shape_state_multi_plane(&mut multi, 3, 2, false, false);
    assert!(multi.b_should_flip_normal_to_view && multi.b_disable_backface_culling);
    assert_eq!(multi.num_vertices_in_slice, 9);
    let mut multi_acc = FNiagaraRibbonShapeGeometryData::default();
    FNiagaraRendererRibbons::generate_shape_state_multi_plane(&mut multi_acc, 2, 1, true, false);
    assert!(!multi_acc.b_should_flip_normal_to_view && !multi_acc.b_disable_backface_culling);
    assert_eq!(
        multi_acc.slice_triangle_to_vertex_ids.as_slice(),
        [0, 1, 5, 4, 2, 3, 7, 6]
    );

    let mut tube = FNiagaraRibbonShapeGeometryData::default();
    FNiagaraRendererRibbons::generate_shape_state_tube(&mut tube, 6, false);
    assert_eq!(tube.num_vertices_in_slice, 7);
    assert_vec2_near(
        tube.slice_vertex_data[0].position,
        tube.slice_vertex_data[6].position,
        "Tube seam",
    );
    assert_vec2_near(
        tube.slice_vertex_data[1].normal,
        [
            tube.slice_vertex_data[1].position[0] * 2.0,
            tube.slice_vertex_data[1].position[1] * 2.0,
        ],
        "Tube outward",
    );

    let custom_pts = [
        FNiagaraRibbonShapePoint {
            position: [1.0, 0.0],
            normal: [0.0, 0.0],
            texture_v: 0.0,
        },
        FNiagaraRibbonShapePoint {
            position: [0.0, 2.0],
            normal: [0.0, -1.0],
            texture_v: 0.0,
        },
        FNiagaraRibbonShapePoint {
            position: [-3.0, 0.0],
            normal: [0.0, 0.0],
            texture_v: 0.0,
        },
        FNiagaraRibbonShapePoint {
            position: [0.0, -4.0],
            normal: [0.0, 0.0],
            texture_v: 0.0,
        },
    ];
    let mut closed = FNiagaraRibbonShapeGeometryData::default();
    FNiagaraRendererRibbons::generate_shape_state_custom(&mut closed, &custom_pts, true, true);
    assert_eq!(closed.num_vertices_in_slice, 5);
    assert_vec2_near(
        closed.slice_vertex_data[2].normal,
        [-1.0, 0.0],
        "Derived outward",
    );
    assert_vec2_near(
        closed.slice_vertex_data[1].normal,
        [0.0, -1.0],
        "Explicit normal",
    );
    assert_eq!(
        closed.slice_triangle_to_vertex_ids.as_slice(),
        [0, 1, 1, 2, 2, 3, 3, 4]
    );
    assert!(load_half(store_half(-0.75)) == -0.75);
}

/// Compare Niagara white-box state with the optional UE6 oracle snapshot.
pub fn run() -> Result<(), String> {
    sim_oracle::check_entries("niagara_whitebox.txt", &whitebox_entries())?;
    curve_and_spline_ue6_parity()?;
    effect_type_and_lights_parity()?;
    collision_texture_and_rt_parity()?;
    renderer_layout_and_cache_ue6_parity()?;
    renderer_sort_and_cull_ue6_parity()?;
    ribbon_shape_ue6_parity();
    niagara_ue6_automation_parity::run()?;
    Ok(())
}
