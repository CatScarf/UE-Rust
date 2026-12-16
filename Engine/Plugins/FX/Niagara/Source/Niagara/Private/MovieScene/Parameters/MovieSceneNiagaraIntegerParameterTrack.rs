use crate::compiled_data::FNiagaraVariableBase;
use crate::movie_scene_niagara_integer_parameter_section_template::{
    FMovieSceneNiagaraIntegerChannel, FMovieSceneNiagaraIntegerParameterSectionTemplate,
};

/// Integer MovieScene section owned by `UMovieSceneNiagaraIntegerParameterTrack`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UMovieSceneIntegerSection {
    pub channel: FMovieSceneNiagaraIntegerChannel,
}

/// MovieScene track animating Niagara integer parameters (`UMovieSceneNiagaraIntegerParameterTrack`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UMovieSceneNiagaraIntegerParameterTrack {
    pub parameter: FNiagaraVariableBase,
}

impl UMovieSceneNiagaraIntegerParameterTrack {
    /// Return true only for `"MovieSceneIntegerSection"` (`SupportsType`).
    pub fn supports_type(&self, section_class: &str) -> bool {
        section_class == "MovieSceneIntegerSection"
    }

    /// Create a new empty integer section (`CreateNewSection`).
    pub fn create_new_section(&self) -> UMovieSceneIntegerSection {
        UMovieSceneIntegerSection::default()
    }

    /// Set integer channel default from 4-byte `i32` payload (`SetSectionChannelDefaults`).
    pub fn set_section_channel_defaults(
        &self,
        section: &mut UMovieSceneIntegerSection,
        default_value_data: &[u8],
    ) -> bool {
        if default_value_data.len() != 4 {
            return false;
        }
        let val = i32::from_le_bytes([
            default_value_data[0],
            default_value_data[1],
            default_value_data[2],
            default_value_data[3],
        ]);
        section.channel.default_value = Some(val);
        true
    }

    /// Build integer parameter evaluation template (`CreateTemplateForSection`).
    pub fn create_template_for_section(
        &self,
        section: &UMovieSceneIntegerSection,
    ) -> FMovieSceneNiagaraIntegerParameterSectionTemplate {
        FMovieSceneNiagaraIntegerParameterSectionTemplate::new(
            self.parameter.clone(),
            section.channel.clone(),
        )
    }
}
