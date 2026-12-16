use crate::compiled_data::FNiagaraVariableBase;
use crate::movie_scene_niagara_parameter_section_template::FMovieSceneNiagaraParameterSectionTemplate;
use crate::movie_scene_niagara_vector_parameter_section_template::FMovieSceneNiagaraFloatChannel;

/// Linear color MovieScene evaluation template matching `FMovieSceneNiagaraColorParameterSectionTemplate`.
#[derive(Clone, Debug, Default)]
pub struct FMovieSceneNiagaraColorParameterSectionTemplate {
    pub base: FMovieSceneNiagaraParameterSectionTemplate,
    pub red_channel: FMovieSceneNiagaraFloatChannel,
    pub green_channel: FMovieSceneNiagaraFloatChannel,
    pub blue_channel: FMovieSceneNiagaraFloatChannel,
    pub alpha_channel: FMovieSceneNiagaraFloatChannel,
}

impl FMovieSceneNiagaraColorParameterSectionTemplate {
    /// Construct color parameter section template from RGBA channels.
    pub fn new(
        parameter: FNiagaraVariableBase,
        red_channel: FMovieSceneNiagaraFloatChannel,
        green_channel: FMovieSceneNiagaraFloatChannel,
        blue_channel: FMovieSceneNiagaraFloatChannel,
        alpha_channel: FMovieSceneNiagaraFloatChannel,
    ) -> Self {
        Self {
            base: FMovieSceneNiagaraParameterSectionTemplate::new(parameter, Vec::new()),
            red_channel,
            green_channel,
            blue_channel,
            alpha_channel,
        }
    }

    /// Evaluate animated `FLinearColor` bytes at `time` (`GetAnimatedParameterValue`).
    pub fn get_animated_parameter_value(&self, time: f64, current_value_data: &[u8]) -> Vec<u8> {
        if current_value_data.len() < 16 {
            return Vec::new();
        }
        let mut rgba = [
            read_f32(current_value_data, 0),
            read_f32(current_value_data, 4),
            read_f32(current_value_data, 8),
            read_f32(current_value_data, 12),
        ];
        self.red_channel.evaluate(time, &mut rgba[0]);
        self.green_channel.evaluate(time, &mut rgba[1]);
        self.blue_channel.evaluate(time, &mut rgba[2]);
        self.alpha_channel.evaluate(time, &mut rgba[3]);
        let mut out = Vec::with_capacity(16);
        for c in rgba {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out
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
