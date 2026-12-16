#[path = "niagara_highlight_dbg_common_gpu_dbg_if_stateless_mod_spawn.rs"]
mod niagara_highlight_dbg_common_gpu_dbg_if_stateless_mod_spawn;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::movie_scene_niagara_bool_parameter_track::UMovieSceneNiagaraBoolParameterTrack;
use niagara::movie_scene_niagara_float_parameter_track::UMovieSceneNiagaraFloatParameterTrack;
use niagara::movie_scene_niagara_integer_parameter_track::UMovieSceneNiagaraIntegerParameterTrack;
use niagara::niagara_parameters::{FNiagaraParameterValue, FNiagaraParameters};
use niagara::niagara_scratch_pad_container::{
    FNiagaraScratchPadScriptEntry, UNiagaraScratchPadContainer,
};

/// Execute unit tests for Batch 63 Niagara parameters, scratchpad container, and scalar MovieScene tracks.
pub fn run() -> Result<(), String> {
    test_niagara_parameters()?;
    test_scratch_pad_container()?;
    test_scalar_parameter_tracks()?;
    niagara_highlight_dbg_common_gpu_dbg_if_stateless_mod_spawn::run()?;
    Ok(())
}

/// Verify FNiagaraParameters SetOrAdd, FindParameter, DumpParameters, and constants table override packing.
fn test_niagara_parameters() -> Result<(), String> {
    let mut base = FNiagaraParameters::default();
    base.set_or_add(FNiagaraParameterValue {
        name: "A".to_string(),
        type_name: "Float".to_string(),
        data: 1.0f32.to_le_bytes().to_vec(),
    });
    base.set_or_add(FNiagaraParameterValue {
        name: "B".to_string(),
        type_name: "Int32".to_string(),
        data: 7i32.to_le_bytes().to_vec(),
    });
    let mut ext = FNiagaraParameters::default();
    ext.set_or_add(FNiagaraParameterValue {
        name: "A".to_string(),
        type_name: "Float".to_string(),
        data: 9.0f32.to_le_bytes().to_vec(),
    });
    let packed = base.append_to_constants_table_with_externals(&ext);
    let a = f32::from_le_bytes([packed[0], packed[1], packed[2], packed[3]]);
    let b = i32::from_le_bytes([packed[4], packed[5], packed[6], packed[7]]);
    if (a - 9.0).abs() > 1e-6 || b != 7 || base.dump_parameters().len() != 2 {
        return Err("FNiagaraParameters constants table packing mismatch".to_string());
    }
    base.empty();
    if !base.parameters.is_empty() {
        return Err("FNiagaraParameters::empty failed".to_string());
    }
    Ok(())
}

/// Verify UNiagaraScratchPadContainer outer consistency, unique rename on container merge, and index lookup.
fn test_scratch_pad_container() -> Result<(), String> {
    let mut dst = UNiagaraScratchPadContainer {
        container_id: 1,
        scripts: Vec::new(),
    };
    dst.set_scripts(vec![FNiagaraScratchPadScriptEntry {
        script_id: 10,
        name: "ModuleA".to_string(),
        outer_container_id: 999,
        conditional_post_loaded: false,
    }]);
    if dst.scripts[0].outer_container_id != 1 || !dst.scripts[0].conditional_post_loaded {
        return Err("ScratchPadContainer CheckConsistency failed".to_string());
    }
    let mut src = UNiagaraScratchPadContainer {
        container_id: 2,
        scripts: vec![FNiagaraScratchPadScriptEntry {
            script_id: 20,
            name: "ModuleA".to_string(),
            outer_container_id: 2,
            conditional_post_loaded: false,
        }],
    };
    dst.append_from_container(&mut src);
    if !src.scripts.is_empty()
        || dst.scripts.len() != 2
        || dst.scripts[1].name != "ModuleA_1"
        || dst.find_index_for_script(20) != Some(1)
        || dst.find_script_at_index(1).map(|s| s.script_id) != Some(20)
    {
        return Err("ScratchPadContainer merge/lookup mismatch".to_string());
    }
    Ok(())
}

/// Verify bool, integer, and float MovieScene parameter tracks defaults and template creation.
fn test_scalar_parameter_tracks() -> Result<(), String> {
    let var = FNiagaraVariableBase {
        name: "User.Val".to_string(),
        type_name: "Scalar".to_string(),
        layout_info: Default::default(),
    };
    let int_track = UMovieSceneNiagaraIntegerParameterTrack {
        parameter: var.clone(),
    };
    let mut int_sec = int_track.create_new_section();
    if !int_track.supports_type("MovieSceneIntegerSection")
        || !int_track.set_section_channel_defaults(&mut int_sec, &17i32.to_le_bytes())
    {
        return Err("Integer parameter track defaults failed".to_string());
    }
    let int_tpl = int_track.create_template_for_section(&int_sec);
    let i_out = int_tpl.get_animated_parameter_value(0, &0i32.to_le_bytes());
    if i32::from_le_bytes([i_out[0], i_out[1], i_out[2], i_out[3]]) != 17 {
        return Err("Integer track template output mismatch".to_string());
    }

    let bool_track = UMovieSceneNiagaraBoolParameterTrack {
        parameter: var.clone(),
    };
    let mut bool_sec = bool_track.create_new_section();
    if !bool_track.supports_type("MovieSceneBoolSection")
        || !bool_track.set_section_channel_defaults(&mut bool_sec, &(-1i32).to_le_bytes())
    {
        return Err("Bool parameter track defaults failed".to_string());
    }
    let bool_tpl = bool_track.create_template_for_section(&bool_sec);
    let b_out = bool_tpl.get_animated_parameter_value(0, &0i32.to_le_bytes());
    if i32::from_le_bytes([b_out[0], b_out[1], b_out[2], b_out[3]]) != -1 {
        return Err("Bool track template output mismatch".to_string());
    }

    let flt_track = UMovieSceneNiagaraFloatParameterTrack { parameter: var };
    let mut flt_sec = flt_track.create_new_section();
    if !flt_track.supports_type("MovieSceneFloatSection")
        || !flt_track.set_section_channel_defaults(&mut flt_sec, &3.5f32.to_le_bytes())
    {
        return Err("Float parameter track defaults failed".to_string());
    }
    let flt_tpl = flt_track.create_template_for_section(&flt_sec);
    let f_out = flt_tpl.get_animated_parameter_value(0.0, &0.0f32.to_le_bytes());
    if (f32::from_le_bytes([f_out[0], f_out[1], f_out[2], f_out[3]]) - 3.5).abs() > 1e-6 {
        return Err("Float track template output mismatch".to_string());
    }
    Ok(())
}
