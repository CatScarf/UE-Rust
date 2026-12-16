use crate::integration::sim_oracle;
use niagara::curl_noise::FNiagaraDataInterfaceCurlNoise;
use niagara::curve::UNiagaraDataInterfaceCurve;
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
use niagara::simplex_noise::{jacobian_simplex_alu, simplex_noise_offset_from_seed};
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

/// Compare Niagara white-box state with the optional UE6 oracle snapshot.
pub fn run() -> Result<(), String> {
    sim_oracle::check_entries("niagara_whitebox.txt", &whitebox_entries())?;
    curve_and_spline_ue6_parity()?;
    effect_type_and_lights_parity()?;
    collision_texture_and_rt_parity()?;
    Ok(())
}
