use crate::compiled_data::FNiagaraVariableBase;
use crate::movie_scene_niagara_parameter_section_template::FMovieSceneNiagaraParameterSectionTemplate;

/// Step-interpolated integer MovieScene channel matching `FMovieSceneIntegerChannel`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FMovieSceneNiagaraIntegerChannel {
    pub default_value: Option<i32>,
    pub keys: Vec<(i32, i32)>,
}

impl FMovieSceneNiagaraIntegerChannel {
    /// Evaluate channel at integer `frame` using step interpolation or default value.
    pub fn evaluate(&self, frame: i32, out_value: &mut i32) -> bool {
        if self.keys.is_empty() {
            if let Some(def) = self.default_value {
                *out_value = def;
                return true;
            }
            return false;
        }
        let mut chosen = self.keys[0].1;
        for &(k_frame, k_val) in &self.keys {
            if k_frame <= frame {
                chosen = k_val;
            } else {
                break;
            }
        }
        *out_value = chosen;
        true
    }
}

/// Integer parameter MovieScene template matching `FMovieSceneNiagaraIntegerParameterSectionTemplate`.
#[derive(Clone, Debug, Default)]
pub struct FMovieSceneNiagaraIntegerParameterSectionTemplate {
    pub base: FMovieSceneNiagaraParameterSectionTemplate,
    pub integer_channel: FMovieSceneNiagaraIntegerChannel,
}

impl FMovieSceneNiagaraIntegerParameterSectionTemplate {
    /// Construct integer parameter template for `parameter` and `integer_channel`.
    pub fn new(
        parameter: FNiagaraVariableBase,
        integer_channel: FMovieSceneNiagaraIntegerChannel,
    ) -> Self {
        Self {
            base: FMovieSceneNiagaraParameterSectionTemplate::new(parameter, Vec::new()),
            integer_channel,
        }
    }

    /// Evaluate animated 4-byte `FNiagaraInt32` payload (`GetAnimatedParameterValue`).
    pub fn get_animated_parameter_value(&self, frame: i32, current_value_data: &[u8]) -> Vec<u8> {
        if current_value_data.len() < 4 {
            return Vec::new();
        }
        let mut val = i32::from_le_bytes([
            current_value_data[0],
            current_value_data[1],
            current_value_data[2],
            current_value_data[3],
        ]);
        self.integer_channel.evaluate(frame, &mut val);
        val.to_le_bytes().to_vec()
    }
}
