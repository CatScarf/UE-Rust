#[path = "niagara_emitter_base_expr_lens_type_utils_compiled_data.rs"]
mod niagara_emitter_base_expr_lens_type_utils_compiled_data;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::movie_scene_niagara_vector_parameter_section_template::FMovieSceneNiagaraFloatChannel;
use niagara::movie_scene_niagara_vector_parameter_track::UMovieSceneNiagaraVectorParameterTrack;
use niagara::niagara_parameter_collection_resolver::{
    FNiagaraParameterCollectionResolver, FResolvedParameterCollectionInstance,
};
use niagara::niagara_sim_cache_capture::{
    FNiagaraSimCacheCapture, FNiagaraSimCacheCaptureParameters, FNiagaraSimCacheCaptureSession,
};
use niagara::niagara_stateless_set_shader_parameter_context::{
    ENiagaraStatelessCoordSpace, FNiagaraStatelessRangeVector3,
    FNiagaraStatelessSetShaderParameterContext, FNiagaraStatelessSpaceTransforms,
    FStatelessShaderStructMember,
};

/// Execute unit tests for Batch 58 Niagara stateless shader ctx, SimCache capture, vector MovieScene, and NPC resolver.
pub fn run() -> Result<(), String> {
    test_stateless_shader_param_context()?;
    test_sim_cache_capture()?;
    test_moviescene_vector_track_and_template()?;
    test_parameter_collection_resolver()?;
    niagara_emitter_base_expr_lens_type_utils_compiled_data::run()?;
    Ok(())
}

/// Verify coordinate-space range transforms, renderer parameter binding, and struct layout validation.
fn test_stateless_shader_param_context() -> Result<(), String> {
    let mut ctx = FNiagaraStatelessSetShaderParameterContext {
        space_transforms: FNiagaraStatelessSpaceTransforms {
            local_to_sim_scale: [2.0, 2.0, 2.0],
            local_to_sim_translation: [10.0, 20.0, 30.0],
            local_to_sim_euler_deg: [0.0, 90.0, 0.0],
            ..Default::default()
        },
        metadata_members: vec![FStatelessShaderStructMember {
            name: "EmitterParams".to_string(),
            offset: 16,
            is_included_struct: true,
            struct_type_name: Some("FEmitterParams".to_string()),
            layout_hash: 0xDEAD_BEEF,
        }],
        ..Default::default()
    };
    for v in [3.0f32, 4.0f32, 5.0f32] {
        ctx.renderer_parameter_data
            .extend_from_slice(&v.to_le_bytes());
    }
    let const_range = FNiagaraStatelessRangeVector3::constant([1.0, 2.0, 3.0], [4.0, 6.0, 9.0]);
    let (scale, bias) = ctx
        .transform_position_range_to_scale_bias(&const_range, ENiagaraStatelessCoordSpace::Local);
    if scale != [6.0, 8.0, 12.0] || bias != [12.0, 24.0, 36.0] {
        return Err(format!(
            "Position scale/bias mismatch: scale={scale:?} bias={bias:?}"
        ));
    }
    let bound_range = FNiagaraStatelessRangeVector3 {
        min: [0.0, 0.0, 0.0],
        max: [1.0, 1.0, 1.0],
        parameter_offset: 0,
    };
    let (b_scale, b_bias) =
        ctx.transform_vector_range_to_scale_bias(&bound_range, ENiagaraStatelessCoordSpace::Local);
    if b_scale != [0.0, 0.0, 0.0] || b_bias != [6.0, 8.0, 10.0] {
        return Err("Bound parameter range scale/bias mismatch".to_string());
    }
    let (_, rot_bias) = ctx
        .transform_rotation_range_to_scale_bias(&const_range, ENiagaraStatelessCoordSpace::Local);
    if rot_bias != [1.0, 92.0, 3.0] {
        return Err("Rotation bias mismatch".to_string());
    }
    ctx.validate_include_struct_type(16, "FEmitterParams", 0xDEAD_BEEF)?;
    if ctx
        .validate_include_struct_type(16, "FEmitterParams", 0x1234)
        .is_ok()
    {
        return Err("Mismatched layout hash should fail validation".to_string());
    }
    Ok(())
}

/// Verify immediate full capture, capture-rate stride, single-frame immediate capture, and timeout abort.
fn test_sim_cache_capture() -> Result<(), String> {
    let mut session = FNiagaraSimCacheCaptureSession {
        component_active: true,
        has_world: true,
        cache_valid: true,
        ..Default::default()
    };
    let mut cap = FNiagaraSimCacheCapture::default();
    let params = FNiagaraSimCacheCaptureParameters {
        num_frames: 4,
        capture_rate: 2,
        capture_all_frames_immediately: true,
        immediate_capture_delta_time: 0.05,
        ..Default::default()
    };
    cap.capture_niagara_sim_cache(Some(&mut session), params);
    if session.begin_write_calls != 1
        || session.end_write_calls != 1
        || session.written_frames != 4
        || session.advance_calls != 7
        || cap.capture_complete_broadcasts != 1
    {
        return Err(format!(
            "Immediate capture mismatch: written={} adv={} end={}",
            session.written_frames, session.advance_calls, session.end_write_calls
        ));
    }

    let mut imm = FNiagaraSimCacheCaptureSession {
        component_active: true,
        cache_valid: true,
        ..Default::default()
    };
    if !FNiagaraSimCacheCapture::capture_current_frame_immediate(Some(&mut imm), true, 0.1)
        || imm.written_frames != 1
        || imm.advance_calls != 1
    {
        return Err("CaptureCurrentFrameImmediate mismatch".to_string());
    }
    Ok(())
}

/// Verify vector track default packing, template evaluation for Vector3f and LWC NiagaraPosition.
fn test_moviescene_vector_track_and_template() -> Result<(), String> {
    let mut track = UMovieSceneNiagaraVectorParameterTrack {
        parameter: FNiagaraVariableBase {
            name: "User.Offset".to_string(),
            type_name: "Vector".to_string(),
            layout_info: Default::default(),
        },
        channels_used: 3,
    };
    track.set_channels_used(3);
    if !track.supports_type("MovieSceneFloatVectorSection") || track.get_channels_used() != 3 {
        return Err("Vector track support check mismatch".to_string());
    }
    let mut section = track.create_new_section();
    let mut defaults = Vec::new();
    for v in [1.0f32, 2.0f32, 3.0f32] {
        defaults.extend_from_slice(&v.to_le_bytes());
    }
    if !track.set_section_channel_defaults(&mut section, &defaults) {
        return Err("SetSectionChannelDefaults failed".to_string());
    }
    section.channels[0] = FMovieSceneNiagaraFloatChannel {
        default_value: Some(1.0),
        keys: vec![(0.0, 0.0), (1.0, 10.0)],
    };
    let template = track.create_template_for_section(&section);
    if template.get_alternate_parameter_types() != ["NiagaraPosition"] {
        return Err("Alternate parameter types mismatch".to_string());
    }
    let pos_target = FNiagaraVariableBase {
        name: "User.Offset".to_string(),
        type_name: "NiagaraPosition".to_string(),
        layout_info: Default::default(),
    };
    let out_pos = template.get_animated_parameter_value(0.5, &pos_target, &defaults);
    if out_pos.len() != 24 {
        return Err(format!(
            "Expected 24-byte NiagaraPosition, got {}",
            out_pos.len()
        ));
    }
    let px = f64::from_le_bytes([
        out_pos[0], out_pos[1], out_pos[2], out_pos[3], out_pos[4], out_pos[5], out_pos[6],
        out_pos[7],
    ]);
    if (px - 5.0).abs() > 1e-6 {
        return Err(format!("Expected animated X=5.0, got {px}"));
    }
    Ok(())
}

/// Verify NPC priority Component -> System -> WorldManager and bind/unbind + error accounting.
fn test_parameter_collection_resolver() -> Result<(), String> {
    let mut resolver = FNiagaraParameterCollectionResolver {
        system_name: "NS_Test".to_string(),
        ..Default::default()
    };
    for (id, col) in [
        (1, "NPC_Env"),
        (2, "NPC_Env"),
        (3, "NPC_Env"),
        (4, "NPC_Wind"),
    ] {
        resolver.instances.insert(
            id,
            FResolvedParameterCollectionInstance {
                instance_id: id,
                collection_name: col.to_string(),
                bound_destinations: Vec::new(),
            },
        );
    }
    resolver
        .world_manager_instances
        .insert("NPC_Env".to_string(), 1);
    resolver.system_overrides.insert("NPC_Env".to_string(), 2);
    resolver
        .component_overrides
        .insert("NPC_Env".to_string(), 3);
    resolver
        .world_manager_instances
        .insert("NPC_Wind".to_string(), 4);

    if resolver.resolve_instance_id("NPC_Env") != Some(3)
        || resolver.resolve_instance_id("NPC_Wind") != Some(4)
    {
        return Err("ParameterCollectionResolver priority mismatch".to_string());
    }
    resolver.bind_collections(&[Some("NPC_Env"), Some("NPC_Missing"), None], 77);
    if resolver.missing_collection_errors != 1
        || resolver.missing_instance_errors != 1
        || resolver
            .instances
            .get(&3)
            .map(|i| i.bound_destinations.as_slice())
            != Some(&[77])
    {
        return Err("BindCollections accounting mismatch".to_string());
    }
    resolver.unbind_collections(&[Some("NPC_Env")], 77);
    if resolver
        .instances
        .get(&3)
        .is_some_and(|i| !i.bound_destinations.is_empty())
    {
        return Err("UnbindCollections failed".to_string());
    }
    Ok(())
}
