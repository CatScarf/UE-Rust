#[path = "niagara_compute_readback_uav_array_and_gameplay_burst.rs"]
mod niagara_compute_readback_uav_array_and_gameplay_burst;
use niagara::movie_scene_niagara_system_track_template as ms_track;
use niagara::niagara_component::{ENiagaraAgeUpdateMode, ENiagaraExecutionState};
use niagara::niagara_component_settings::FNiagaraHardwareEnvironment;
use niagara::niagara_module as niagara_mod;
use niagara::niagara_parameter_definitions_subscriber as param_sub;
use niagara::niagara_preview_grid as preview_grid;

/// Execute unit tests for parameter definitions subscriber, preview grid, MovieScene track template, and NiagaraModule.
pub fn run() -> Result<(), String> {
    test_parameter_definitions_subscriber()?;
    test_preview_grid()?;
    test_movie_scene_track_template()?;
    test_niagara_module()?;
    niagara_compute_readback_uav_array_and_gameplay_burst::run()?;
    Ok(())
}

/// Verify deferred name matching, subscription dirty tracking, and cycle-safe cook dependency walking.
fn test_parameter_definitions_subscriber() -> Result<(), String> {
    let mut coord = param_sub::FNiagaraParamDefNameMatchCoordinator::default();
    let editor_env = param_sub::FParamDefLoadEnvironment {
        is_editor: true,
        is_running_commandlet: false,
        is_running_cook_commandlet: false,
        asset_registry_search_all_assets: false,
        asset_registry_loading_assets: false,
    };
    if !coord.is_full_load_pending(&editor_env)
        || coord.can_name_match(&editor_env)
        || coord.get_name_match_state(&editor_env)
            != param_sub::ENiagaraParameterDefinitionNameMatchState::NotStarted
    {
        return Err("Initial editor name-match state mismatch".to_string());
    }

    let mut sub = param_sub::FNiagaraParameterDefinitionsSubscriber {
        subscriptions: vec![
            param_sub::FParameterDefinitionsSubscription {
                definitions: None,
                cached_change_id_hash: 0,
            },
            param_sub::FParameterDefinitionsSubscription {
                definitions: Some(param_sub::FNiagaraParameterDefinitionsAsset {
                    unique_id: 1,
                    package_name: "/Game/PD_Main".to_string(),
                    change_id_hash: 42,
                    parameter_ids: vec![10],
                }),
                cached_change_id_hash: 1,
            },
        ],
        ..Default::default()
    };
    let ran_immediate = sub.post_load_definitions_subscriptions(77, &mut coord, &editor_env);
    if ran_immediate || sub.subscriptions.len() != 1 || coord.deferred_owner_ids != vec![77] {
        return Err(
            "Deferred PostLoadDefinitionsSubscriptions pruning/queueing failed".to_string(),
        );
    }
    let flushed = coord.on_all_parameter_definitions_loaded();
    if flushed != vec![77]
        || coord.get_name_match_state(&editor_env)
            != param_sub::ENiagaraParameterDefinitionNameMatchState::Complete
    {
        return Err("OnAllParameterDefinitionsLoaded flush state mismatch".to_string());
    }

    // Cook dependency walker with redirector cycle + script -> collection + loaded subscription.
    let mut reg = param_sub::FCookPackageRegistry::new();
    reg.insert(
        "/Game/NS_Root".to_string(),
        param_sub::FCookPackageNode {
            kind: param_sub::ECookDependencyPackageKind::ScriptOrEmitter,
            dependencies: vec![
                "/Game/R_CycleA".into(),
                "/Game/R_ToDef".into(),
                "/Game/ModA".into(),
            ],
            loaded_subscription_packages: vec!["/Game/PD_Loaded".into()],
        },
    );
    reg.insert(
        "/Game/R_CycleA".to_string(),
        param_sub::FCookPackageNode {
            kind: param_sub::ECookDependencyPackageKind::Redirector,
            dependencies: vec!["/Game/R_CycleB".into()],
            ..Default::default()
        },
    );
    reg.insert(
        "/Game/R_CycleB".to_string(),
        param_sub::FCookPackageNode {
            kind: param_sub::ECookDependencyPackageKind::Redirector,
            dependencies: vec!["/Game/R_CycleA".into()],
            ..Default::default()
        },
    );
    reg.insert(
        "/Game/R_ToDef".to_string(),
        param_sub::FCookPackageNode {
            kind: param_sub::ECookDependencyPackageKind::Redirector,
            dependencies: vec!["/Game/PD_Moved".into()],
            ..Default::default()
        },
    );
    reg.insert(
        "/Game/PD_Moved".to_string(),
        param_sub::FCookPackageNode {
            kind: param_sub::ECookDependencyPackageKind::Definitions,
            ..Default::default()
        },
    );
    reg.insert(
        "/Game/ModA".to_string(),
        param_sub::FCookPackageNode {
            kind: param_sub::ECookDependencyPackageKind::ScriptOrEmitter,
            dependencies: vec!["/Game/NPC_Global".into(), "/Game/OtherTex".into()],
            ..Default::default()
        },
    );
    reg.insert(
        "/Game/NPC_Global".to_string(),
        param_sub::FCookPackageNode {
            kind: param_sub::ECookDependencyPackageKind::Collection,
            ..Default::default()
        },
    );
    reg.insert(
        "/Game/OtherTex".to_string(),
        param_sub::FCookPackageNode {
            kind: param_sub::ECookDependencyPackageKind::Other,
            ..Default::default()
        },
    );

    let deps = param_sub::FCookDependencyWalker::collect_cook_dependencies(
        "/Game/NS_Root",
        &["/Game/NS_Root".to_string()],
        &reg,
        true,
    );
    let expected = vec![
        "/Game/ModA",
        "/Game/NPC_Global",
        "/Game/PD_Loaded",
        "/Game/PD_Moved",
        "/Game/R_ToDef",
    ];
    if deps != expected {
        return Err(format!(
            "Cook dependency walker mismatch: got {deps:?}, expected {expected:?}"
        ));
    }
    Ok(())
}

/// Verify ANiagaraPreviewGrid generation, spacing, parameter interpolation, pause, and reset modes.
fn test_preview_grid() -> Result<(), String> {
    let mut grid = preview_grid::ANiagaraPreviewGrid {
        system_name: Some("NS_Test".to_string()),
        reset_mode: preview_grid::ENiagaraPreviewGridResetMode::All,
        preview_axis_x: Some(preview_grid::ENiagaraPreviewAxis::InterpParamFloat {
            param: "User.Speed".to_string(),
            count: 3,
            min: 0.0,
            max: 100.0,
        }),
        preview_axis_y: Some(preview_grid::ENiagaraPreviewAxis::InterpParamInt32 {
            param: "User.Count".to_string(),
            count: 2,
            min: 10,
            max: 20,
        }),
        ..Default::default()
    };
    grid.tick_actor();
    if grid.cells.len() != 6 || grid.num_x != 3 || grid.num_y != 2 {
        return Err("PreviewGrid cell count mismatch".to_string());
    }
    let mid = &grid.cells[grid.preview_index(1, 1)];
    if mid.relative_location != [250.0, 250.0, 0.0]
        || mid.label_x != "User.Speed = 50"
        || mid.label_y != "User.Count = 20"
    {
        return Err(format!(
            "PreviewGrid cell interpolation/layout mismatch: {mid:?}"
        ));
    }

    // Deactivate all and tick -> ResetMode::All reactivates all cells.
    grid.deactivate_previews();
    grid.tick_previews();
    if !grid.cells.iter().all(|c| c.active) {
        return Err("ResetMode::All did not reactivate all inactive cells".to_string());
    }
    grid.set_paused(true);
    if grid.actor_tick_enabled || !grid.cells.iter().all(|c| c.paused) {
        return Err("SetPaused did not pause cells and actor tick".to_string());
    }
    Ok(())
}

/// Verify MovieScene Niagara track evaluation, desired-age quarter-frame offset, shared token skip, and restore.
fn test_movie_scene_track_template() -> Result<(), String> {
    let track = ms_track::FMovieSceneNiagaraSystemTrackImplementation {
        spawn_section_start_frame: 10,
        spawn_section_end_frame: 70,
        spawn_section_start_behavior: ms_track::ENiagaraSystemSpawnSectionStartBehavior::Activate,
        spawn_section_evaluate_behavior:
            ms_track::ENiagaraSystemSpawnSectionEvaluateBehavior::ActivateIfInactive,
        spawn_section_end_behavior:
            ms_track::ENiagaraSystemSpawnSectionEndBehavior::SetSystemInactive,
        age_update_mode: ENiagaraAgeUpdateMode::DesiredAge,
        allow_scalability: false,
    };

    let shared = [55u64];
    if track.evaluate(55, &shared).is_some() {
        return Err("Track should yield to shared SimCache marker token".to_string());
    }
    let token = track
        .evaluate(99, &shared)
        .ok_or_else(|| "Expected execution token for unbound object".to_string())?;

    let mut comp = ms_track::FMovieSceneNiagaraComponentState {
        is_active: false,
        force_solo: false,
        rendering_enabled: true,
        desired_age: 0.0,
        ..Default::default()
    };
    let ctx = ms_track::FMovieSceneNiagaraEvalContext {
        current_frame: 40,
        range_start_frame: 39,
        range_end_frame: 40,
        frame_rate_num: 30,
        frame_rate_den: 1,
        display_rate_num: 30,
        display_rate_den: 1,
        evaluation_type: ms_track::EMovieSceneEvaluationType::FrameLocked,
        is_pre_roll: false,
    };
    let pre = token.execute(&ctx, &mut comp);
    // 30 frames at 30fps = 1.0s + seek_delta(1/30)/4 = 1.0 + 1/120
    let expected_age = 1.0 + (1.0 / 30.0) / 4.0;
    if !comp.is_active || !comp.force_solo || (comp.desired_age - expected_age).abs() > 1.0e-5 {
        return Err(format!(
            "MovieScene desired age execution mismatch: {comp:?}"
        ));
    }

    // Past end frame sets requested state Inactive.
    let end_ctx = ms_track::FMovieSceneNiagaraEvalContext {
        current_frame: 75,
        range_start_frame: 74,
        range_end_frame: 75,
        is_pre_roll: true,
        ..ctx
    };
    token.execute(&end_ctx, &mut comp);
    if comp.requested_execution_state != Some(ENiagaraExecutionState::Inactive)
        || comp.rendering_enabled
    {
        return Err("MovieScene end behavior or pre-roll rendering toggle mismatch".to_string());
    }

    pre.restore_state(&mut comp);
    if comp.is_active || comp.force_solo || !comp.rendering_enabled {
        return Err("PreAnimatedToken restore_state mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraModuleRuntime startup/shutdown, cook NDC disable, frame ticks, and half type mapping.
fn test_niagara_module() -> Result<(), String> {
    if niagara_mod::get_half_variant_type_name("Position") != Some("HalfVec3")
        || niagara_mod::get_half_variant_type_name("Quat") != Some("HalfVec4")
        || !niagara_mod::is_half_type_name("HalfVec2")
        || niagara_mod::is_half_type_name("Float")
    {
        return Err("Half type mapping mismatch".to_string());
    }

    let mut module = niagara_mod::FNiagaraModuleRuntime::default();
    module.startup_module(true, 1, 2);
    if !module.module_started
        || module.data_channels_enabled
        || module.get_internal_asset_tag_definitions().len() != 5
    {
        return Err(
            "Cook startup should disable data channels and expose 5 tag definitions".to_string(),
        );
    }

    module.on_data_channels_enabled_changed(true, false);
    if !module.data_channels_enabled || module.data_channel_reinit_count != 1 {
        return Err("OnDataChannelsEnabledChanged runtime reinit mismatch".to_string());
    }

    module.data_channel_refresh_requested = true;
    let polled = module.on_world_tick_start(10, 0.01);
    if polled != 2 || module.data_channel_refresh_count != 1 {
        return Err(format!(
            "OnWorldTickStart poll budget or refresh mismatch: polled={polled}"
        ));
    }

    module.insights.channel_active = true;
    module.on_begin_frame(&FNiagaraHardwareEnvironment::default());
    if !module.insights.stats_listener_registered {
        return Err("OnBeginFrame did not update FNiagaraInsights listener".to_string());
    }
    module.shutdown_module();
    if module.module_started || module.debugger_client.is_some() {
        return Err("ShutdownModule did not tear down runtime state".to_string());
    }
    Ok(())
}
