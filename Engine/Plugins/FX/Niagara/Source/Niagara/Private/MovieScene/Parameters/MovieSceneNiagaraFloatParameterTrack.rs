use crate::compiled_data::FNiagaraVariableBase;
use crate::movie_scene_niagara_float_parameter_section_template::FMovieSceneNiagaraFloatParameterSectionTemplate;
use crate::movie_scene_niagara_vector_parameter_section_template::FMovieSceneNiagaraFloatChannel;

/// Float MovieScene section owned by `UMovieSceneNiagaraFloatParameterTrack`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UMovieSceneFloatSection {
    pub channel: FMovieSceneNiagaraFloatChannel,
}

/// MovieScene track animating Niagara float parameters (`UMovieSceneNiagaraFloatParameterTrack`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UMovieSceneNiagaraFloatParameterTrack {
    pub parameter: FNiagaraVariableBase,
}

impl UMovieSceneNiagaraFloatParameterTrack {
    /// Return true only for `"MovieSceneFloatSection"` (`SupportsType`).
    pub fn supports_type(&self, section_class: &str) -> bool {
        section_class == "MovieSceneFloatSection"
    }

    /// Create a new empty float section (`CreateNewSection`).
    pub fn create_new_section(&self) -> UMovieSceneFloatSection {
        UMovieSceneFloatSection::default()
    }

    /// Set float channel default from 4-byte `f32` payload (`SetSectionChannelDefaults`).
    pub fn set_section_channel_defaults(
        &self,
        section: &mut UMovieSceneFloatSection,
        default_value_data: &[u8],
    ) -> bool {
        if default_value_data.len() != 4 {
            return false;
        }
        let val = f32::from_le_bytes([
            default_value_data[0],
            default_value_data[1],
            default_value_data[2],
            default_value_data[3],
        ]);
        section.channel.default_value = Some(val);
        true
    }

    /// Build float parameter evaluation template (`CreateTemplateForSection`).
    pub fn create_template_for_section(
        &self,
        section: &UMovieSceneFloatSection,
    ) -> FMovieSceneNiagaraFloatParameterSectionTemplate {
        FMovieSceneNiagaraFloatParameterSectionTemplate::new(
            self.parameter.clone(),
            section.channel.clone(),
        )
    }
}
