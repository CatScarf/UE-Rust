use crate::compiled_data::FNiagaraVariableBase;
use crate::movie_scene_niagara_vector_parameter_section_template::{
    FMovieSceneNiagaraFloatChannel, FMovieSceneNiagaraVectorParameterSectionTemplate,
};

/// Float vector MovieScene section owned by `UMovieSceneNiagaraVectorParameterTrack`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UMovieSceneFloatVectorSection {
    pub channels_used: i32,
    pub channels: [FMovieSceneNiagaraFloatChannel; 4],
}

impl UMovieSceneFloatVectorSection {
    /// Create a new float vector section configured for `channels_used` channels.
    pub fn new(channels_used: i32) -> Self {
        Self {
            channels_used,
            channels: Default::default(),
        }
    }
}

/// MovieScene track animating 2/3/4-channel Niagara vector parameters (`UMovieSceneNiagaraVectorParameterTrack`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UMovieSceneNiagaraVectorParameterTrack {
    pub parameter: FNiagaraVariableBase,
    pub channels_used: i32,
}

impl UMovieSceneNiagaraVectorParameterTrack {
    /// Return true only for `"MovieSceneFloatVectorSection"` matching `SupportsType`.
    pub fn supports_type(&self, section_class_name: &str) -> bool {
        section_class_name == "MovieSceneFloatVectorSection"
    }

    /// Create a new float vector section initialized with `channels_used` (`CreateNewSection`).
    pub fn create_new_section(&self) -> UMovieSceneFloatVectorSection {
        UMovieSceneFloatVectorSection::new(self.channels_used)
    }

    /// Populate section channel default values from raw little-endian float bytes (`SetSectionChannelDefaults`).
    pub fn set_section_channel_defaults(
        &self,
        section: &mut UMovieSceneFloatVectorSection,
        default_value_data: &[u8],
    ) -> bool {
        let count = section.channels_used;
        if !(2..=4).contains(&count) || default_value_data.len() != (count as usize) * 4 {
            return false;
        }
        for (idx, chan) in section.channels.iter_mut().enumerate().take(count as usize) {
            let off = idx * 4;
            let val = f32::from_le_bytes([
                default_value_data[off],
                default_value_data[off + 1],
                default_value_data[off + 2],
                default_value_data[off + 3],
            ]);
            chan.default_value = Some(val);
        }
        true
    }

    /// Build an evaluation template from `section` matching `CreateTemplateForSection`.
    pub fn create_template_for_section(
        &self,
        section: &UMovieSceneFloatVectorSection,
    ) -> FMovieSceneNiagaraVectorParameterSectionTemplate {
        let count = section.channels_used.clamp(0, 4) as usize;
        let component_channels = section.channels[..count].to_vec();
        FMovieSceneNiagaraVectorParameterSectionTemplate::new(
            self.parameter.clone(),
            component_channels,
            section.channels_used,
        )
    }

    /// Return configured vector channel count (`GetChannelsUsed`).
    pub fn get_channels_used(&self) -> i32 {
        self.channels_used
    }

    /// Set configured vector channel count (`SetChannelsUsed`).
    pub fn set_channels_used(&mut self, channels_used: i32) {
        self.channels_used = channels_used;
    }
}
