#[path = "niagara_params_scratchpad_scalar_tracks.rs"]
mod niagara_params_scratchpad_scalar_tracks;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::movie_scene_niagara_bool_parameter_section_template::{
    FMovieSceneNiagaraBoolChannel, FMovieSceneNiagaraBoolParameterSectionTemplate,
};
use niagara::movie_scene_niagara_float_parameter_section_template::FMovieSceneNiagaraFloatParameterSectionTemplate;
use niagara::movie_scene_niagara_integer_parameter_section_template::{
    FMovieSceneNiagaraIntegerChannel, FMovieSceneNiagaraIntegerParameterSectionTemplate,
};
use niagara::movie_scene_niagara_parameter_track::UMovieSceneNiagaraParameterTrack;
use niagara::movie_scene_niagara_track::UMovieSceneNiagaraTrack;
use niagara::movie_scene_niagara_vector_parameter_section_template::FMovieSceneNiagaraFloatChannel;

/// Execute unit tests for Batch 62 MovieScene scalar parameter templates and base tracks.
pub fn run() -> Result<(), String> {
    test_bool_int_float_templates()?;
    test_parameter_and_base_tracks()?;
    niagara_params_scratchpad_scalar_tracks::run()?;
    Ok(())
}

/// Verify bool (-1/0), integer, and float MovieScene parameter templates.
fn test_bool_int_float_templates() -> Result<(), String> {
    let var = FNiagaraVariableBase {
        name: "User.Flag".to_string(),
        type_name: "NiagaraBool".to_string(),
        layout_info: Default::default(),
    };
    let bool_tpl = FMovieSceneNiagaraBoolParameterSectionTemplate::new(
        var.clone(),
        FMovieSceneNiagaraBoolChannel {
            default_value: Some(false),
            keys: vec![(0, false), (10, true)],
        },
    );
    let b_bytes = bool_tpl.get_animated_parameter_value(12, &0i32.to_le_bytes());
    if i32::from_le_bytes([b_bytes[0], b_bytes[1], b_bytes[2], b_bytes[3]]) != -1 {
        return Err("Bool template should encode true as -1".to_string());
    }

    let int_tpl = FMovieSceneNiagaraIntegerParameterSectionTemplate::new(
        var.clone(),
        FMovieSceneNiagaraIntegerChannel {
            default_value: Some(1),
            keys: vec![(0, 5), (20, 42)],
        },
    );
    let i_bytes = int_tpl.get_animated_parameter_value(25, &0i32.to_le_bytes());
    if i32::from_le_bytes([i_bytes[0], i_bytes[1], i_bytes[2], i_bytes[3]]) != 42 {
        return Err("Integer template step evaluation mismatch".to_string());
    }

    let flt_tpl = FMovieSceneNiagaraFloatParameterSectionTemplate::new(
        var,
        FMovieSceneNiagaraFloatChannel {
            default_value: Some(0.0),
            keys: vec![(0.0, 2.0), (1.0, 6.0)],
        },
    );
    let f_bytes = flt_tpl.get_animated_parameter_value(0.5, &0.0f32.to_le_bytes());
    let f_val = f32::from_le_bytes([f_bytes[0], f_bytes[1], f_bytes[2], f_bytes[3]]);
    if (f_val - 4.0).abs() > 1e-6 {
        return Err(format!("Float template interpolation mismatch: {f_val}"));
    }
    Ok(())
}

/// Verify base UMovieSceneNiagaraParameterTrack and UMovieSceneNiagaraTrack section management.
fn test_parameter_and_base_tracks() -> Result<(), String> {
    let mut param_track = UMovieSceneNiagaraParameterTrack::default();
    let var = FNiagaraVariableBase {
        name: "User.Rate".to_string(),
        type_name: "Float".to_string(),
        layout_info: Default::default(),
    };
    param_track.set_parameter(var.clone());
    if param_track.get_parameter() != &var {
        return Err("ParameterTrack getter/setter mismatch".to_string());
    }

    let mut track = UMovieSceneNiagaraTrack::default();
    if !track.is_empty() {
        return Err("New MovieSceneNiagaraTrack should be empty".to_string());
    }
    track.add_section(10);
    track.add_section(20);
    track.add_section(30);
    if !track.has_section(20) || track.get_all_sections() != [10, 20, 30] {
        return Err("MovieSceneNiagaraTrack add/has mismatch".to_string());
    }
    track.remove_section(20);
    if track.remove_section_at(0) != Some(10) || track.get_all_sections() != [30] {
        return Err("MovieSceneNiagaraTrack remove mismatch".to_string());
    }
    track.remove_all_animation_data();
    if !track.is_empty() || track.all_sections_removed_notifications != 1 {
        return Err("MovieSceneNiagaraTrack remove_all mismatch".to_string());
    }
    Ok(())
}
