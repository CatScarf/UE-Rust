use crate::compiled_data::FNiagaraVariableBase;
use crate::movie_scene_niagara_color_parameter_section_template::FMovieSceneNiagaraColorParameterSectionTemplate;
use crate::movie_scene_niagara_vector_parameter_section_template::FMovieSceneNiagaraFloatChannel;

/// Color MovieScene section owned by `UMovieSceneNiagaraColorParameterTrack`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UMovieSceneColorSection {
    pub red_channel: FMovieSceneNiagaraFloatChannel,
    pub green_channel: FMovieSceneNiagaraFloatChannel,
    pub blue_channel: FMovieSceneNiagaraFloatChannel,
    pub alpha_channel: FMovieSceneNiagaraFloatChannel,
}

/// MovieScene track animating Niagara `FLinearColor` parameters (`UMovieSceneNiagaraColorParameterTrack`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UMovieSceneNiagaraColorParameterTrack {
    pub parameter: FNiagaraVariableBase,
}

impl UMovieSceneNiagaraColorParameterTrack {
    /// Return true only for `"MovieSceneColorSection"` matching `SupportsType`.
    pub fn supports_type(&self, section_class: &str) -> bool {
        section_class == "MovieSceneColorSection"
    }

    /// Create a new empty color section matching `CreateNewSection`.
    pub fn create_new_section(&self) -> UMovieSceneColorSection {
        UMovieSceneColorSection::default()
    }

    /// Populate RGBA channel default values from 16-byte `FLinearColor` payload (`SetSectionChannelDefaults`).
    pub fn set_section_channel_defaults(
        &self,
        section: &mut UMovieSceneColorSection,
        default_value_data: &[u8],
    ) -> bool {
        if default_value_data.len() != 16 {
            return false;
        }
        section.red_channel.default_value = Some(read_f32(default_value_data, 0));
        section.green_channel.default_value = Some(read_f32(default_value_data, 4));
        section.blue_channel.default_value = Some(read_f32(default_value_data, 8));
        section.alpha_channel.default_value = Some(read_f32(default_value_data, 12));
        true
    }

    /// Build color evaluation template from `section` matching `CreateTemplateForSection`.
    pub fn create_template_for_section(
        &self,
        section: &UMovieSceneColorSection,
    ) -> FMovieSceneNiagaraColorParameterSectionTemplate {
        FMovieSceneNiagaraColorParameterSectionTemplate::new(
            self.parameter.clone(),
            section.red_channel.clone(),
            section.green_channel.clone(),
            section.blue_channel.clone(),
            section.alpha_channel.clone(),
        )
    }
}

/// Read little-endian `f32` from `bytes` at `offset`.
fn read_f32(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}
