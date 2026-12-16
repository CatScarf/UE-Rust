#[path = "niagara_user_redir_collision_platform_paramref_preview.rs"]
mod niagara_user_redir_collision_platform_paramref_preview;
use std::sync::Arc;

use niagara::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use niagara::dataset::FNiagaraDataBuffer;
use niagara::movie_scene_niagara_parameter_section_template as ms_param;
use niagara::niagara_data_channel_handler as ndc_h;
use niagara::niagara_data_set_debug_accessor::{FNiagaraDataSetDebugAccessor, half_bits_to_f32};
use niagara::niagara_sim_cache_debug_data as sim_dbg;
use niagara::niagara_simulation_task_priority::ENiagaraTickingGroup;
use niagara::niagara_uv_quad_tree::{FNiagaraUvBox2D, FNiagaraUvQuadTree};

/// Execute unit tests for NDC Handler, SimCacheDebugData, MovieScene param template, UV quadtree, and DataSetDebugAccessor.
pub fn run() -> Result<(), String> {
    test_data_channel_handler()?;
    test_sim_cache_debug_data()?;
    test_movie_scene_parameter_template()?;
    test_uv_quadtree()?;
    test_dataset_debug_accessor()?;
    niagara_user_redir_collision_platform_paramref_preview::run()?;
    Ok(())
}

/// Verify UNiagaraDataChannelHandler subscriptions, notification dispatch, compaction, and cleanup.
fn test_data_channel_handler() -> Result<(), String> {
    let mut handler = ndc_h::UNiagaraDataChannelHandler::default();
    handler.init(77, "FNDCAccessContext_Islands", 3);
    let data_id = handler.create_data();
    if handler.tracked_data.len() != 1
        || handler.subscribe_legacy(None, ndc_h::FNiagaraDataChannelSearchParameters::default())
            != -1
    {
        return Err("NDC handler init/invalid subscribe mismatch".to_string());
    }
    let tok_a = handler.subscribe_with_context(
        Some(101),
        ndc_h::FNdcAccessContextInst {
            context_type_name: "FNDCAccessContext_Islands".to_string(),
            owner_component_id: Some(11),
            location: [1.0, 2.0, 3.0],
            override_location: true,
            valid: true,
        },
    );
    let tok_b = handler.subscribe_legacy(
        Some(202),
        ndc_h::FNiagaraDataChannelSearchParameters::default(),
    );
    if tok_a != 1 || tok_b != 2 {
        return Err("NDC handler subscription token mismatch".to_string());
    }
    let delivered = handler.notify_subscribers(data_id, 4, 3, |sub| {
        if sub.subscriber_id == 101 {
            Some(data_id)
        } else {
            None
        }
    });
    if delivered.len() != 1
        || delivered[0].context.first_new_data_index != 4
        || delivered[0].context.last_new_data_index != 6
        || !handler.unsubscribe(tok_b)
    {
        return Err("NDC handler notification/unsubscribe mismatch".to_string());
    }
    handler.tick(0.016, ENiagaraTickingGroup::PostPhysics);
    handler.tracked_data[0].alive = false;
    handler.begin_frame(0.016);
    if !handler.tracked_data.is_empty() || handler.current_tg != ENiagaraTickingGroup::PrePhysics {
        return Err("NDC handler BeginFrame compaction mismatch".to_string());
    }
    handler.begin_destroy();
    if !handler.marked_garbage || handler.is_ready_for_finish_destroy() {
        return Err("NDC handler BeginDestroy fence mismatch".to_string());
    }
    Ok(())
}

/// Verify UNiagaraSimCacheDebugData filters DI/UObject params and deduplicates identical stores.
fn test_sim_cache_debug_data() -> Result<(), String> {
    let store_a = sim_dbg::FSimCacheDebugParameterStore {
        parameters: vec![
            sim_dbg::FSimCacheDebugParameter {
                name: "User.Speed".to_string(),
                type_name: "float".to_string(),
                is_data_interface: false,
                is_uobject: false,
                offset: 0,
                data: 4.0f32.to_le_bytes().to_vec(),
            },
            sim_dbg::FSimCacheDebugParameter {
                name: "User.MeshDI".to_string(),
                type_name: "StaticMeshDI".to_string(),
                is_data_interface: true,
                is_uobject: false,
                offset: 4,
                data: vec![1, 2, 3, 4],
            },
        ],
    };
    let input = sim_dbg::FSimCacheSystemDebugCaptureInput {
        override_parameters: Some(store_a.clone()),
        instance_parameters: store_a.clone(),
        emitters: vec![sim_dbg::FSimCacheEmitterDebugCaptureInput {
            emitter_name: "Sparks".to_string(),
            renderer_bindings: store_a,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut debug_data = sim_dbg::UNiagaraSimCacheDebugData::default();
    debug_data.capture_frame(0, &input);
    debug_data.capture_frame(1, &input);
    if debug_data.parameter_stores.len() != 1
        || debug_data
            .find_parameter_store(1, "Sparks RendererBindings")
            .map(|s| s.parameters.len())
            != Some(1)
    {
        return Err("SimCacheDebugData deduplication mismatch".to_string());
    }
    Ok(())
}

/// Verify FMovieSceneNiagaraParameterSectionTemplate alternate-type resolution and restore token.
fn test_movie_scene_parameter_template() -> Result<(), String> {
    let target_var = FNiagaraVariableBase {
        name: "User.Color".to_string(),
        type_name: "LinearColor".to_string(),
        ..Default::default()
    };
    let mut comp = ms_param::FMovieSceneNiagaraComponentTarget {
        component_id: 5,
        ..Default::default()
    };
    comp.asset_exposed_parameters.insert(
        ("User.Color".to_string(), "Vec4".to_string()),
        vec![0, 0, 128, 63],
    );
    let mut template = ms_param::FMovieSceneNiagaraParameterSectionTemplate::new(
        target_var,
        vec!["Vec4".to_string()],
    );
    template.initialize(&[comp.clone()]);
    if template.cached_component_data.len() != 1
        || template.cached_component_data[0].target_parameter.type_name != "Vec4"
    {
        return Err("MovieScene parameter template initialize mismatch".to_string());
    }
    let tokens = template.evaluate(1.5, |_t, _var, _cur| vec![0, 0, 0, 64]);
    let restore = tokens[0].execute(&mut comp);
    if comp
        .override_parameters
        .get(&("User.Color".to_string(), "Vec4".to_string()))
        != Some(&vec![0, 0, 0, 64])
    {
        return Err("MovieScene parameter token execute mismatch".to_string());
    }
    restore.restore_state(&mut comp);
    if !comp.override_parameters.is_empty() {
        return Err("MovieScene pre-animated restore mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraUvQuadTree splitting, large-element retention, Freeze layout, and point query.
fn test_uv_quadtree() -> Result<(), String> {
    let mut qt = FNiagaraUvQuadTree::new(2, 4);
    qt.insert(10, FNiagaraUvBox2D::new([0.05, 0.05], [0.20, 0.20]));
    qt.insert(11, FNiagaraUvBox2D::new([0.10, 0.10], [0.25, 0.25]));
    qt.insert(12, FNiagaraUvBox2D::new([0.70, 0.70], [0.90, 0.90]));
    qt.insert(13, FNiagaraUvBox2D::new([0.05, 0.05], [0.95, 0.95]));
    if !qt.child_trees[0].is_internal {
        return Err("UV quadtree did not split at capacity".to_string());
    }
    let frozen = qt.freeze();
    let bl_hits = FNiagaraUvQuadTree::query_frozen_point(&frozen, [0.12, 0.12]);
    let tr_hits = FNiagaraUvQuadTree::query_frozen_point(&frozen, [0.80, 0.80]);
    if !bl_hits.contains(&10)
        || !bl_hits.contains(&11)
        || !bl_hits.contains(&13)
        || !tr_hits.contains(&12)
        || !tr_hits.contains(&13)
        || tr_hits.contains(&10)
    {
        return Err("UV quadtree frozen query mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraDataSetDebugAccessor float/int/half reads and NaN validation callbacks.
fn test_dataset_debug_accessor() -> Result<(), String> {
    let mut compiled = FNiagaraDataSetCompiledData::new();
    compiled.variables.push(FNiagaraVariableBase {
        name: "Position".to_string(),
        type_name: "Vec3".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 3,
            int32_components: 0,
            half_components: 0,
        },
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "State".to_string(),
        type_name: "ENiagaraState".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 1,
            half_components: 0,
        },
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "HalfAge".to_string(),
        type_name: "Half".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 0,
            half_components: 1,
        },
    });
    compiled.build_layout();
    let compiled_arc = Arc::new(compiled);
    let mut buf = FNiagaraDataBuffer::new(Arc::clone(&compiled_arc));
    buf.allocate(2, false);
    buf.set_num_instances(2);
    if let Some(c0) = buf.get_float_component_mut(0) {
        c0[0] = 3.25f32.to_bits();
        c0[1] = f32::NAN.to_bits();
    }
    if let Some(i0) = buf.get_int32_component_mut(0) {
        i0[0] = 7;
        i0[1] = (-2i32) as u32;
    }
    if let Some(h0) = buf.get_half_component_mut(0) {
        h0[0] = 0x3C00;
        h0[1] = 0x4000;
    }
    let mut pos_acc = FNiagaraDataSetDebugAccessor::default();
    let mut state_acc = FNiagaraDataSetDebugAccessor::default();
    let mut half_acc = FNiagaraDataSetDebugAccessor::default();
    if !pos_acc.init(&compiled_arc, "Position")
        || (pos_acc.read_float(&buf, 0, 0) - 3.25).abs() > 1e-6
        || !state_acc.init(&compiled_arc, "State")
        || !state_acc.is_enum
        || state_acc.read_int(&buf, 1, 0) != -2
        || !half_acc.init(&compiled_arc, "HalfAge")
        || (half_acc.read_half(&buf, 1, 0) - 2.0).abs() > 1e-6
        || (half_bits_to_f32(0x3C00) - 1.0).abs() > 1e-6
    {
        return Err("DataSetDebugAccessor read mismatch".to_string());
    }
    let mut all_errors = Vec::new();
    let ok_all = FNiagaraDataSetDebugAccessor::validate_data_buffer_all(
        &compiled_arc,
        &buf,
        |v, inst, c| all_errors.push((v.name.clone(), inst, c)),
    );
    if ok_all || all_errors != vec![("Position".to_string(), 1, 0)] {
        return Err("DataSetDebugAccessor NaN validation mismatch".to_string());
    }
    Ok(())
}
