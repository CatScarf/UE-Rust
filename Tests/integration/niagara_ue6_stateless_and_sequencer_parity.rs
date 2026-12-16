use niagara::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use niagara::movie_scene_niagara_bool_parameter_track::UMovieSceneNiagaraBoolParameterTrack;
use niagara::movie_scene_niagara_color_parameter_track::UMovieSceneNiagaraColorParameterTrack;
use niagara::movie_scene_niagara_float_parameter_track::UMovieSceneNiagaraFloatParameterTrack;
use niagara::movie_scene_niagara_integer_parameter_track::UMovieSceneNiagaraIntegerParameterTrack;
use niagara::movie_scene_niagara_parameter_section_template::{
    FMovieSceneNiagaraComponentTarget, FSetParameterValueExecutionToken,
};
use niagara::movie_scene_niagara_system_track::{
    ENiagaraTrackAgeUpdateMode, UMovieSceneNiagaraSystemTrack,
};
use niagara::movie_scene_niagara_vector_parameter_section_template::FMovieSceneNiagaraFloatChannel;
use niagara::movie_scene_niagara_vector_parameter_track::UMovieSceneNiagaraVectorParameterTrack;
use niagara::niagara_baker_output::UNiagaraBakerOutput;
use niagara::niagara_baker_output_sparse_volume_texture::UNiagaraBakerOutputSparseVolumeTexture;
use niagara::niagara_data_interface_static_mesh_uv_mapping::{
    FStaticMeshUvLodData, FStaticMeshUvMapping,
};
use niagara::niagara_sim_cache_capture::{
    FNiagaraSimCacheCapture, FNiagaraSimCacheCaptureParameters, FNiagaraSimCacheCaptureSession,
};
use niagara::niagara_stateless_common::ENiagaraCoordinateSpace;
use niagara::niagara_stateless_emitter_data_build_context::FNiagaraStatelessEmitterDataBuildContext;
use niagara::niagara_stateless_expression_color::FNiagaraStatelessExpressionColor;
use niagara::niagara_stateless_expression_float::FNiagaraStatelessExpressionFloat;
use niagara::niagara_stateless_expression_vec3::FNiagaraStatelessExpressionVec3;
use niagara::niagara_stateless_module_acceleration_force as accel_mod;
use niagara::niagara_stateless_module_calculate_accurate_velocity as calc_vel;
use niagara::niagara_stateless_module_common::direction_to_quat;
use niagara::niagara_stateless_module_gravity_force as grav_mod;
use niagara::niagara_stateless_particle_sim_exec_data::FStatelessParticleSimulationExecData;
use niagara::niagara_stateless_set_shader_parameter_context::{
    ENiagaraStatelessCoordSpace, FNiagaraStatelessRangeVector3,
    FNiagaraStatelessSetShaderParameterContext, FNiagaraStatelessSpaceTransforms,
};
use niagara::niagara_stateless_spawn_info::FNiagaraStatelessSpawnInfo;

/// Execute Gate C white-box parity tests for Stateless simulation, MovieScene Sequencer tracks, SimCache capture, and UV quadtree mapping.
pub fn run() -> Result<(), String> {
    stateless_expressions_and_pipeline_parity()?;
    moviescene_sequencer_tracks_parity()?;
    sim_cache_capture_uv_quadtree_and_baker_parity()?;
    Ok(())
}

/// Verify stateless expression evaluation, force accumulation, exec layout, and shader parameter packing.
fn stateless_expressions_and_pipeline_parity() -> Result<(), String> {
    let mut build_ctx = FNiagaraStatelessEmitterDataBuildContext::default();
    let expr_f = FNiagaraStatelessExpressionFloat::Divide(
        Box::new(FNiagaraStatelessExpressionFloat::Constant(12.0)),
        Box::new(FNiagaraStatelessExpressionFloat::Constant(3.0)),
    )
    .build(&mut build_ctx);
    if expr_f != FNiagaraStatelessExpressionFloat::Constant(4.0) {
        return Err("Stateless Float expression constant fold mismatch".to_string());
    }

    let expr_v3 = FNiagaraStatelessExpressionVec3::Add(
        Box::new(FNiagaraStatelessExpressionVec3::Binding {
            name: "User.Vel".to_string(),
            parameter_offset_bytes: 0,
        }),
        Box::new(FNiagaraStatelessExpressionVec3::Constant([1.0, 2.0, 3.0])),
    )
    .build(&mut build_ctx);
    let expr_col = FNiagaraStatelessExpressionColor::Multiply(
        Box::new(FNiagaraStatelessExpressionColor::Constant([
            1.0, 0.5, 0.25, 1.0,
        ])),
        Box::new(FNiagaraStatelessExpressionColor::Constant([
            0.5, 0.5, 2.0, 1.0,
        ])),
    )
    .build(&mut build_ctx);
    let mut store = Vec::new();
    for v in [10.0f32, 20.0, 30.0] {
        store.extend_from_slice(&v.to_le_bytes());
    }
    if expr_v3.evaluate(&store) != [11.0, 22.0, 33.0]
        || expr_col.evaluate(&store) != [0.5, 0.25, 0.5, 1.0]
    {
        return Err("Stateless Vec3/Color expression evaluation mismatch".to_string());
    }

    let g = grav_mod::UNiagaraStatelessModuleGravityForce::default();
    let a = accel_mod::UNiagaraStatelessModuleAccelerationForce {
        coordinate_space: ENiagaraCoordinateSpace::World,
        acceleration_min: [0.0, 0.0, 180.0],
        acceleration_max: [0.0, 0.0, 180.0],
        ..Default::default()
    };
    let mut space = ENiagaraCoordinateSpace::Simulation;
    let mut fmin = [0.0; 3];
    let mut fmax = [0.0; 3];
    g.build_emitter_data(&mut fmin, &mut fmax);
    a.build_emitter_data(&mut space, &mut fmin, &mut fmax);
    if fmin != [0.0, 0.0, -800.0] || space != ENiagaraCoordinateSpace::World {
        return Err(format!(
            "Stateless gravity+accel accumulation mismatch: fmin={fmin:?}"
        ));
    }

    let cv = calc_vel::UNiagaraStatelessModuleCalculateAccurateVelocity::default();
    let mut vel = vec![[0.0; 3]];
    let mut prev_vel = vec![[0.0; 3]];
    cv.simulate_particles(
        &[[5.0, 10.0, 15.0]],
        &[[1.0, 2.0, 3.0]],
        2.0,
        &mut vel,
        &mut prev_vel,
    );
    if vel[0] != [8.0, 16.0, 24.0] {
        return Err(format!("CalculateAccurateVelocity mismatch: {vel:?}"));
    }

    let q = direction_to_quat([0.0, 0.0, -1.0]);
    if (q[1] - 1.0).abs() > 1e-5 || q[3].abs() > 1e-5 {
        return Err(format!("DirectionToQuat antiparallel mismatch: {q:?}"));
    }
    if !FNiagaraStatelessSpawnInfo::default().is_valid(Some(2.0)) {
        return Err("Default stateless burst spawn info must be valid".to_string());
    }

    let param_ctx = FNiagaraStatelessSetShaderParameterContext {
        space_transforms: FNiagaraStatelessSpaceTransforms {
            local_to_sim_scale: [2.0, 2.0, 2.0],
            local_to_sim_translation: [5.0, 0.0, 0.0],
            ..Default::default()
        },
        ..Default::default()
    };
    let range = FNiagaraStatelessRangeVector3::constant([1.0, 2.0, 3.0], [3.0, 4.0, 5.0]);
    let (scale, bias) = param_ctx
        .transform_position_range_to_scale_bias(&range, ENiagaraStatelessCoordSpace::Local);
    if scale != [4.0, 4.0, 4.0] || bias != [7.0, 4.0, 6.0] {
        return Err(format!(
            "Stateless shader range transform mismatch: {scale:?} {bias:?}"
        ));
    }

    let mut compiled = FNiagaraDataSetCompiledData::default();
    compiled.variables.push(FNiagaraVariableBase {
        name: "Position".to_string(),
        type_name: "Vec3".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 3,
            int32_components: 0,
            half_components: 0,
        },
    });
    compiled.build_layout();
    let exec = FStatelessParticleSimulationExecData::build(&compiled, &compiled.variables)?;
    if exec.required_component_byte_size != 0 || exec.variable_component_offsets[0].num != 3 {
        return Err("StatelessParticleSimulationExecData mismatch".to_string());
    }
    Ok(())
}

/// Verify all MovieScene parameter tracks (Bool, Int, Float, Vector/Position, Color, SystemTrack) and pre-animated restore.
fn moviescene_sequencer_tracks_parity() -> Result<(), String> {
    let mut comp = FMovieSceneNiagaraComponentTarget {
        component_id: 1,
        ..Default::default()
    };

    let bool_var = FNiagaraVariableBase {
        name: "User.Active".to_string(),
        type_name: "NiagaraBool".to_string(),
        ..Default::default()
    };
    let bool_track = UMovieSceneNiagaraBoolParameterTrack {
        parameter: bool_var.clone(),
    };
    let mut bool_sec = bool_track.create_new_section();
    bool_track.set_section_channel_defaults(&mut bool_sec, &(-1i32).to_le_bytes());
    let bool_val = bool_track
        .create_template_for_section(&bool_sec)
        .get_animated_parameter_value(0, &0i32.to_le_bytes());
    let tok = FSetParameterValueExecutionToken {
        component_id: 1,
        parameter: bool_var.clone(),
        data: bool_val,
    };
    let restore = tok.execute(&mut comp);
    if comp.find_parameter_data(&bool_var) != Some(&(-1i32).to_le_bytes()) {
        return Err("MovieScene bool execution token failed to apply".to_string());
    }
    restore.restore_state(&mut comp);
    if comp.find_parameter_data(&bool_var).is_some() {
        return Err("MovieScene pre-animated restore failed to remove unset override".to_string());
    }

    let int_track = UMovieSceneNiagaraIntegerParameterTrack::default();
    let mut int_sec = int_track.create_new_section();
    int_track.set_section_channel_defaults(&mut int_sec, &21i32.to_le_bytes());
    let int_out = int_track
        .create_template_for_section(&int_sec)
        .get_animated_parameter_value(0, &0i32.to_le_bytes());

    let flt_track = UMovieSceneNiagaraFloatParameterTrack::default();
    let mut flt_sec = flt_track.create_new_section();
    flt_track.set_section_channel_defaults(&mut flt_sec, &2.5f32.to_le_bytes());
    let flt_out = flt_track
        .create_template_for_section(&flt_sec)
        .get_animated_parameter_value(0.0, &0.0f32.to_le_bytes());

    let vec_track = UMovieSceneNiagaraVectorParameterTrack {
        parameter: FNiagaraVariableBase {
            name: "User.Target".to_string(),
            type_name: "Vec3".to_string(),
            ..Default::default()
        },
        channels_used: 3,
    };
    let mut vec_sec = vec_track.create_new_section();
    vec_sec.channels[0] = FMovieSceneNiagaraFloatChannel {
        default_value: Some(1.0),
        keys: vec![(0.0, 0.0), (1.0, 20.0)],
    };
    let pos_var = FNiagaraVariableBase {
        name: "User.Target".to_string(),
        type_name: "NiagaraPosition".to_string(),
        ..Default::default()
    };
    let pos_out = vec_track
        .create_template_for_section(&vec_sec)
        .get_animated_parameter_value(0.5, &pos_var, &[0u8; 12]);

    let col_track = UMovieSceneNiagaraColorParameterTrack::default();
    let mut col_sec = col_track.create_new_section();
    let mut rgba = Vec::new();
    for c in [0.1f32, 0.2, 0.3, 1.0] {
        rgba.extend_from_slice(&c.to_le_bytes());
    }
    col_track.set_section_channel_defaults(&mut col_sec, &rgba);
    let col_out = col_track
        .create_template_for_section(&col_sec)
        .get_animated_parameter_value(0.0, &[0u8; 16]);

    let mut sys_track = UMovieSceneNiagaraSystemTrack::default();
    let mut spawn = sys_track.create_new_section();
    spawn.inclusive_start_frame = 0;
    spawn.exclusive_end_frame = 60;
    spawn.age_update_mode = ENiagaraTrackAgeUpdateMode::DesiredAge;
    sys_track.sections.push(spawn);
    if i32::from_le_bytes([int_out[0], int_out[1], int_out[2], int_out[3]]) != 21
        || (f32::from_le_bytes([flt_out[0], flt_out[1], flt_out[2], flt_out[3]]) - 2.5).abs() > 1e-6
        || pos_out.len() != 24
        || col_out != rgba
        || !sys_track.post_compile()
        || !sys_track.populate_evaluation_tree()
    {
        return Err("MovieScene scalar/vector/color/system track parity mismatch".to_string());
    }
    Ok(())
}

/// Verify SimCache immediate capture cadence, StaticMesh UV quadtree barycentric queries, and Baker output paths.
fn sim_cache_capture_uv_quadtree_and_baker_parity() -> Result<(), String> {
    let mut session = FNiagaraSimCacheCaptureSession {
        component_active: true,
        has_world: true,
        cache_valid: true,
        ..Default::default()
    };
    let mut capture = FNiagaraSimCacheCapture::default();
    capture.capture_niagara_sim_cache(
        Some(&mut session),
        FNiagaraSimCacheCaptureParameters {
            num_frames: 5,
            capture_rate: 1,
            capture_all_frames_immediately: true,
            ..Default::default()
        },
    );
    if session.written_frames != 5 || session.end_write_calls != 1 {
        return Err(format!(
            "SimCacheCapture immediate frames mismatch: written={}",
            session.written_frames
        ));
    }

    let lod = FStaticMeshUvLodData {
        allow_cpu_access: true,
        num_tex_coords: 1,
        indices: vec![0, 1, 2, 0, 2, 3],
        uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
    };
    let mut uv_map = FStaticMeshUvMapping::new(1, 0, 0);
    uv_map.build_quad_tree(&lod);
    let hit = uv_map.find_first_triangle(&lod, [0.75, 0.25], 1e-4);
    if hit.map(|(t, _)| t) != Some(0) {
        return Err("StaticMeshUvMapping triangle lookup mismatch".to_string());
    }

    let svt = UNiagaraBakerOutputSparseVolumeTexture {
        base: UNiagaraBakerOutput::new("Smoke:01"),
        source_binding_name: "Density".to_string(),
        name_number: 2,
        ..Default::default()
    };
    let path = svt.base.get_asset_path(
        "{AssetFolder}/{AssetName}_{OutputName}_{FrameIndex}",
        "/Game/FX",
        "NS_Smoke",
        7,
    );
    if path != "/Game/FX/NS_Smoke_Smoke_01_007" || svt.make_output_name() != "SparseVolume_2" {
        return Err(format!("Baker output path formatting mismatch: {path}"));
    }
    Ok(())
}
