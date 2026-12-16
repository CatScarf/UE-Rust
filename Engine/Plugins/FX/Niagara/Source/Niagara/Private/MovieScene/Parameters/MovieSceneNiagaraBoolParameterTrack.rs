use crate::compiled_data::FNiagaraVariableBase;
use crate::movie_scene_niagara_bool_parameter_section_template::{
    FMovieSceneNiagaraBoolChannel, FMovieSceneNiagaraBoolParameterSectionTemplate,
};

/// Bool MovieScene section owned by `UMovieSceneNiagaraBoolParameterTrack`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UMovieSceneBoolSection {
    pub channel: FMovieSceneNiagaraBoolChannel,
}

/// MovieScene track animating Niagara bool parameters (`UMovieSceneNiagaraBoolParameterTrack`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UMovieSceneNiagaraBoolParameterTrack {
    pub parameter: FNiagaraVariableBase,
}

impl UMovieSceneNiagaraBoolParameterTrack {
    /// Return true only for `"MovieSceneBoolSection"` (`SupportsType`).
    pub fn supports_type(&self, section_class: &str) -> bool {
        section_class == "MovieSceneBoolSection"
    }

    /// Create a new empty bool section (`CreateNewSection`).
    pub fn create_new_section(&self) -> UMovieSceneBoolSection {
        UMovieSceneBoolSection::default()
    }

    /// Set bool channel default from 4-byte `FNiagaraBool` (`-1` true / `0` false) (`SetSectionChannelDefaults`).
    pub fn set_section_channel_defaults(
        &self,
        section: &mut UMovieSceneBoolSection,
        default_value_data: &[u8],
    ) -> bool {
        if default_value_data.len() != 4 {
            return false;
        }
        let raw = i32::from_le_bytes([
            default_value_data[0],
            default_value_data[1],
            default_value_data[2],
            default_value_data[3],
        ]);
        section.channel.default_value = Some(raw != 0);
        true
    }

    /// Build bool parameter evaluation template (`CreateTemplateForSection`).
    pub fn create_template_for_section(
        &self,
        section: &UMovieSceneBoolSection,
    ) -> FMovieSceneNiagaraBoolParameterSectionTemplate {
        FMovieSceneNiagaraBoolParameterSectionTemplate::new(
            self.parameter.clone(),
            section.channel.clone(),
        )
    }
}
