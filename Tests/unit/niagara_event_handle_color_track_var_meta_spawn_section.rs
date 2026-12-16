#[path = "niagara_moviescene_scalar_templates_and_base_tracks.rs"]
mod niagara_moviescene_scalar_templates_and_base_tracks;
use std::collections::BTreeMap;

use niagara::compiled_data::FNiagaraVariableBase;
use niagara::movie_scene_niagara_color_parameter_track::UMovieSceneNiagaraColorParameterTrack;
use niagara::movie_scene_niagara_system_spawn_section::{
    EMovieSceneSpawnCompletionMode, UMovieSceneNiagaraSystemSpawnSection,
};
use niagara::movie_scene_niagara_system_track::{
    ENiagaraSpawnSectionEndBehavior, ENiagaraTrackAgeUpdateMode,
};
use niagara::movie_scene_niagara_vector_parameter_section_template::FMovieSceneNiagaraFloatChannel;
use niagara::niagara_event_handler_handle::{
    FNiagaraEventHandlerEmitterView, FNiagaraEventHandlerHandle, FNiagaraEventHandlerScriptEntry,
};
use niagara::niagara_variable_meta_data::{
    ENiagaraInputWidgetType, FNiagaraInputParameterCustomization, FNiagaraVariableMetaData,
};

/// Execute unit tests for Batch 61 Niagara event handler handle, color track/template, variable metadata, and spawn section.
pub fn run() -> Result<(), String> {
    test_event_handler_handle()?;
    test_color_parameter_track_and_template()?;
    test_variable_metadata()?;
    test_system_spawn_section()?;
    niagara_moviescene_scalar_templates_and_base_tracks::run()?;
    Ok(())
}

/// Verify event handler handle validation, version check, and resolution.
fn test_event_handler_handle() -> Result<(), String> {
    let script = FNiagaraEventHandlerScriptEntry {
        script_id: 99,
        is_particle_event_script: true,
        usage_id: [10, 20, 30, 40],
        source_event_name: "OnCollide".to_string(),
        max_events_per_frame: 64,
    };
    let mut emitter = FNiagaraEventHandlerEmitterView {
        emitter_id: 7,
        emitter_version: [1, 2, 3, 4],
        event_handlers: vec![script.clone()],
    };
    let handle = FNiagaraEventHandlerHandle::from_script(&emitter, &script);
    if !handle.is_valid(Some(&emitter)) || handle.get_script_id(Some(&emitter)) != Some(99) {
        return Err("EventHandlerHandle resolution failed".to_string());
    }
    emitter.emitter_version = [9, 9, 9, 9];
    if handle.is_valid(Some(&emitter)) {
        return Err("EventHandlerHandle must reject mismatched emitter version".to_string());
    }
    Ok(())
}

/// Verify color track defaults and RGBA MovieScene template evaluation.
fn test_color_parameter_track_and_template() -> Result<(), String> {
    let track = UMovieSceneNiagaraColorParameterTrack {
        parameter: FNiagaraVariableBase {
            name: "User.Tint".to_string(),
            type_name: "LinearColor".to_string(),
            layout_info: Default::default(),
        },
    };
    if !track.supports_type("MovieSceneColorSection") {
        return Err("Color track SupportsType mismatch".to_string());
    }
    let mut section = track.create_new_section();
    let mut default_bytes = Vec::new();
    for c in [0.2f32, 0.4, 0.6, 1.0] {
        default_bytes.extend_from_slice(&c.to_le_bytes());
    }
    if !track.set_section_channel_defaults(&mut section, &default_bytes) {
        return Err("Color SetSectionChannelDefaults failed".to_string());
    }
    section.red_channel = FMovieSceneNiagaraFloatChannel {
        default_value: Some(0.2),
        keys: vec![(0.0, 0.0), (1.0, 1.0)],
    };
    let template = track.create_template_for_section(&section);
    let out = template.get_animated_parameter_value(0.5, &default_bytes);
    if out.len() != 16 {
        return Err("Color animated byte length mismatch".to_string());
    }
    let r = f32::from_le_bytes([out[0], out[1], out[2], out[3]]);
    let g = f32::from_le_bytes([out[4], out[5], out[6], out[7]]);
    if (r - 0.5).abs() > 1e-6 || (g - 0.4).abs() > 1e-6 {
        return Err(format!("Color evaluation mismatch: r={r}, g={g}"));
    }
    Ok(())
}

/// Verify property metadata widget customization parsing and user-editable metadata copy.
fn test_variable_metadata() -> Result<(), String> {
    let mut props = BTreeMap::new();
    props.insert("WidgetType".to_string(), "Slider".to_string());
    props.insert("ClampMin".to_string(), "0.5".to_string());
    props.insert("ClampMax".to_string(), "10.0".to_string());
    props.insert("Delta".to_string(), "0.25".to_string());
    let cust = FNiagaraInputParameterCustomization::make_from_property_metadata(&props);
    if cust.widget_type != ENiagaraInputWidgetType::Slider
        || !cust.has_min_value
        || !cust.has_max_value
        || !cust.has_step_width
        || (cust.step_width - 0.25).abs() > 1e-6
    {
        return Err("InputParameterCustomization parse mismatch".to_string());
    }
    let src = FNiagaraVariableMetaData {
        description: "Speed multiplier".to_string(),
        category_name: "Motion".to_string(),
        widget_customization: cust,
        variable_guid: [9, 9, 9, 9],
        cached_namespaceless_variable_name: "Src".to_string(),
        ..Default::default()
    };
    let mut dst = FNiagaraVariableMetaData {
        variable_guid: [1, 2, 3, 4],
        cached_namespaceless_variable_name: "Dst".to_string(),
        ..Default::default()
    };
    dst.copy_user_editable_meta_data(&src);
    if dst.description != "Speed multiplier"
        || dst.variable_guid != [1, 2, 3, 4]
        || dst.cached_namespaceless_variable_name != "Dst"
    {
        return Err("CopyUserEditableMetaData should preserve GUID/cached name".to_string());
    }
    Ok(())
}

/// Verify UMovieSceneNiagaraSystemSpawnSection defaults and setters.
fn test_system_spawn_section() -> Result<(), String> {
    let mut sec = UMovieSceneNiagaraSystemSpawnSection::default();
    if sec.completion_mode != EMovieSceneSpawnCompletionMode::RestoreState
        || sec.get_allow_scalability()
    {
        return Err("SystemSpawnSection default mismatch".to_string());
    }
    sec.set_section_end_behavior(ENiagaraSpawnSectionEndBehavior::Deactivate);
    sec.set_age_update_mode(ENiagaraTrackAgeUpdateMode::DesiredAgeNoSeek);
    sec.set_allow_scalability(true);
    if sec.get_section_end_behavior() != ENiagaraSpawnSectionEndBehavior::Deactivate
        || sec.get_age_update_mode() != ENiagaraTrackAgeUpdateMode::DesiredAgeNoSeek
        || !sec.get_allow_scalability()
    {
        return Err("SystemSpawnSection setter mismatch".to_string());
    }
    Ok(())
}
