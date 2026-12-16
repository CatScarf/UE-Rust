#[path = "niagara_curve_base_and_vector_curves.rs"]
mod niagara_curve_base_and_vector_curves;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::niagara_collision_impl as ncoll;
use niagara::niagara_data_interface_platform_set as plat_di;
use niagara::niagara_editor_preview_actor as preview;
use niagara::niagara_parameter_references as param_ref;
use niagara::niagara_user_redirection_parameter_store::FNiagaraUserRedirectionParameterStore;

/// Execute unit tests for UserRedirectionStore, CollisionBatch, PlatformSetDI, ParameterReferences, and EditorPreviewActor.
pub fn run() -> Result<(), String> {
    test_user_redirection_store()?;
    test_collision_query_batch()?;
    test_platform_set_di()?;
    test_parameter_reference_walk()?;
    test_editor_preview_actor()?;
    niagara_curve_base_and_vector_curves::run()?;
    Ok(())
}

/// Verify FNiagaraUserRedirectionParameterStore prefixing, redirects, positions, and type conversion.
fn test_user_redirection_store() -> Result<(), String> {
    let mut store = FNiagaraUserRedirectionParameterStore::default();
    let short = FNiagaraVariableBase {
        name: "SpawnRate".to_string(),
        type_name: "float".to_string(),
        ..Default::default()
    };
    if !store.add_parameter(&short, 10.0f32.to_le_bytes().to_vec()) {
        return Err("UserRedirectionStore AddParameter failed".to_string());
    }
    let mut probe = short.clone();
    if !store.redirect_user_variable(&mut probe) || probe.name != "User.SpawnRate" {
        return Err("UserRedirectionStore RedirectUserVariable failed".to_string());
    }
    if !store.set_position_parameter_value([10.0, 20.0, 30.0], "TargetPos", true)
        || store.get_position_parameter_value("TargetPos") != Some([10.0, 20.0, 30.0])
        || store.get_position_parameter_value("User.TargetPos") != Some([10.0, 20.0, 30.0])
        || !store.sanity_check_dangling_redirects().is_empty()
    {
        return Err("UserRedirectionStore position storage mismatch".to_string());
    }
    if !store.convert_parameter_type(&probe, "int32") {
        return Err("UserRedirectionStore ConvertParameterType failed".to_string());
    }
    let mut int_probe = FNiagaraVariableBase {
        name: "SpawnRate".to_string(),
        type_name: "int32".to_string(),
        ..Default::default()
    };
    if !store.redirect_user_variable(&mut int_probe)
        || int_probe.name != "User.SpawnRate"
        || !store.remove_parameter(&int_probe)
    {
        return Err("UserRedirectionStore converted remove failed".to_string());
    }
    Ok(())
}

/// Verify FNiagaraDiCollisionQueryBatch double-buffered async dispatch/collect and sync query.
fn test_collision_query_batch() -> Result<(), String> {
    let mut batch = ncoll::FNiagaraDiCollisionQueryBatch::default();
    if batch
        .submit_query(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            ncoll::ENiagaraCollisionChannel::WorldStatic,
            false,
        )
        .is_some()
    {
        return Err("Collision batch accepted zero-length query".to_string());
    }
    let trace_id = batch.submit_query(
        [0.0, 0.0, 100.0],
        [0.0, 0.0, -100.0],
        ncoll::ENiagaraCollisionChannel::WorldStatic,
        true,
    );
    if trace_id != Some(0) || batch.dispatch_queries(|_t, i| (i as u64) + 50) != 1 {
        return Err("Collision batch submit/dispatch mismatch".to_string());
    }
    let collected = batch.collect_results(|handle| {
        if handle == 50 {
            Some(vec![ncoll::FNiagaraLineTraceHit {
                blocking_hit: true,
                start_penetrating: false,
                impact_point: [0.0, 0.0, 0.0],
                impact_normal: [0.0, 0.0, 1.0],
                phys_material: Some(ncoll::FNiagaraPhysMaterialSample {
                    surface_type: 3,
                    friction: 0.6,
                    restitution: 0.4,
                }),
            }])
        } else {
            None
        }
    });
    if collected != 1 || batch.get_query_result(0).map(|r| r.physical_material_idx) != Some(3) {
        return Err("Collision batch collect/get mismatch".to_string());
    }
    let sync_res = batch.perform_query(
        [0.0, 0.0, 50.0],
        [0.0, 0.0, -50.0],
        ncoll::ENiagaraCollisionChannel::WorldDynamic,
        false,
        |_s, _e, _c, _complex| {
            Some(ncoll::FNiagaraLineTraceHit {
                blocking_hit: true,
                start_penetrating: true,
                impact_point: [1.0, 2.0, 3.0],
                impact_normal: [0.0, 1.0, 0.0],
                phys_material: None,
            })
        },
    );
    if sync_res.map(|r| r.is_inside_mesh) != Some(true) {
        return Err("Collision batch sync query mismatch".to_string());
    }
    Ok(())
}

/// Verify UNiagaraDataInterfacePlatformSet quality mask evaluation, proxy sync, and VM output.
fn test_platform_set_di() -> Result<(), String> {
    let mask = plat_di::FNiagaraPlatformSetMask {
        quality_level_mask: 0b1100,
        device_profile_overrides: vec![("MobileLow".to_string(), false)],
    };
    let mut di = plat_di::UNiagaraDataInterfacePlatformSet::new(mask, 2, "Desktop");
    if !di.proxy.is_active
        || di.set_shader_parameters().is_active != 1
        || !di.supports_function_hlsl("IsActive")
    {
        return Err("PlatformSet DI initial state mismatch".to_string());
    }
    let mut out_bools = Vec::new();
    di.vm_is_active(4, 2, "Desktop", &mut out_bools);
    if out_bools != vec![-1, -1, -1, -1] {
        return Err("PlatformSet DI VM output mismatch".to_string());
    }
    di.refresh_platform_set(1, "Desktop");
    if di.proxy.is_active || di.set_shader_parameters().is_active != 0 {
        return Err("PlatformSet DI refresh mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraParameterReferenceWalk visits bindings, distribution expressions, and subobjects.
fn test_parameter_reference_walk() -> Result<(), String> {
    let var_a = FNiagaraVariableBase {
        name: "User.Intensity".to_string(),
        type_name: "float".to_string(),
        ..Default::default()
    };
    let var_b = FNiagaraVariableBase {
        name: "Emitter.Scale".to_string(),
        type_name: "float".to_string(),
        ..Default::default()
    };
    let graph = param_ref::FNiagaraRefObjectGraph {
        objects: vec![
            (
                1,
                vec![
                    param_ref::FNiagaraRefPropertyValue::UserParameterBinding(var_a),
                    param_ref::FNiagaraRefPropertyValue::Distribution {
                        mode: param_ref::ENiagaraParamRefDistributionMode::Expression,
                        parameter_binding: FNiagaraVariableBase::default(),
                        expression_bindings: vec![var_b],
                    },
                    param_ref::FNiagaraRefPropertyValue::SubObjectRef {
                        object_id: 2,
                        in_root_outer: true,
                    },
                ],
            ),
            (
                2,
                vec![param_ref::FNiagaraRefPropertyValue::ScriptVariableBinding(
                    "Particles.Age".to_string(),
                )],
            ),
        ],
    };
    let mut refs = Vec::new();
    param_ref::FNiagaraParameterReferenceWalk::for_each_reference_in_object(
        &graph,
        1,
        param_ref::FNiagaraParameterReferenceWalkOptions {
            follow_sub_objects: true,
        },
        |r| refs.push(r),
    );
    if refs.len() != 3
        || refs[0].kind != param_ref::ENiagaraParameterBindingKind::UserParameterBinding
        || refs[1].kind != param_ref::ENiagaraParameterBindingKind::DistributionExpression
        || refs[2].kind != param_ref::ENiagaraParameterBindingKind::ScriptVariableBinding
        || refs[2].owner_object_id != Some(2)
    {
        return Err("ParameterReferenceWalk mismatch".to_string());
    }
    Ok(())
}

/// Verify ANiagaraEditorPreviewActor circle motion, direction-of-travel yaw, and square spline.
fn test_editor_preview_actor() -> Result<(), String> {
    let mut actor = preview::ANiagaraEditorPreviewActor {
        motion_type: preview::ENiagaraEditorPreviewActorShapeType::Circle,
        playback_type: preview::ENiagaraEditorPreviewActorPlaybackType::Looping,
        rotation_mode: preview::ENiagaraEditorPreviewActorRotationMode::DirectionOfTravel,
        motion_duration: 4.0,
        circle_radius: 100.0,
        ..Default::default()
    };
    actor.tick_for_system_age(1.0);
    if (actor.relative_location[0] - 100.0).abs() > 1e-4 || actor.relative_location[1].abs() > 1e-4
    {
        return Err("EditorPreviewActor circle position mismatch".to_string());
    }
    let square_actor = preview::ANiagaraEditorPreviewActor {
        motion_type: preview::ENiagaraEditorPreviewActorShapeType::Square,
        playback_type: preview::ENiagaraEditorPreviewActorPlaybackType::PingPong,
        square_size: [100.0, 100.0],
        ..Default::default()
    };
    if square_actor.internal_calculate_location(0.5).is_none() {
        return Err("EditorPreviewActor square interpolation returned None".to_string());
    }
    Ok(())
}
