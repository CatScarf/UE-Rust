use crate::compiled_data::FNiagaraVariableBase;
use crate::movie_scene_niagara_parameter_section_template::FMovieSceneNiagaraParameterSectionTemplate;
use crate::movie_scene_niagara_vector_parameter_section_template::FMovieSceneNiagaraFloatChannel;

/// Float parameter MovieScene template matching `FMovieSceneNiagaraFloatParameterSectionTemplate`.
#[derive(Clone, Debug, Default)]
pub struct FMovieSceneNiagaraFloatParameterSectionTemplate {
    pub base: FMovieSceneNiagaraParameterSectionTemplate,
    pub float_channel: FMovieSceneNiagaraFloatChannel,
}

impl FMovieSceneNiagaraFloatParameterSectionTemplate {
    /// Construct float parameter template for `parameter` and `float_channel`.
    pub fn new(
        parameter: FNiagaraVariableBase,
        float_channel: FMovieSceneNiagaraFloatChannel,
    ) -> Self {
        Self {
            base: FMovieSceneNiagaraParameterSectionTemplate::new(parameter, Vec::new()),
            float_channel,
        }
    }

    /// Evaluate animated 4-byte `FNiagaraFloat` payload (`GetAnimatedParameterValue`).
    pub fn get_animated_parameter_value(&self, time: f64, current_value_data: &[u8]) -> Vec<u8> {
        if current_value_data.len() < 4 {
            return Vec::new();
        }
        let mut val = f32::from_le_bytes([
            current_value_data[0],
            current_value_data[1],
            current_value_data[2],
            current_value_data[3],
        ]);
        self.float_channel.evaluate(time, &mut val);
        val.to_le_bytes().to_vec()
    }
}
