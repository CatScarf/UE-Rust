use crate::compiled_data::FNiagaraVariableBase;
use crate::movie_scene_niagara_parameter_section_template::FMovieSceneNiagaraParameterSectionTemplate;

/// Step-interpolated bool MovieScene channel matching `FMovieSceneBoolChannel`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FMovieSceneNiagaraBoolChannel {
    pub default_value: Option<bool>,
    pub keys: Vec<(i32, bool)>,
}

impl FMovieSceneNiagaraBoolChannel {
    /// Evaluate channel at integer `frame` using step interpolation or default value.
    pub fn evaluate(&self, frame: i32, out_value: &mut bool) -> bool {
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

/// Bool parameter MovieScene template matching `FMovieSceneNiagaraBoolParameterSectionTemplate`.
#[derive(Clone, Debug, Default)]
pub struct FMovieSceneNiagaraBoolParameterSectionTemplate {
    pub base: FMovieSceneNiagaraParameterSectionTemplate,
    pub bool_channel: FMovieSceneNiagaraBoolChannel,
}

impl FMovieSceneNiagaraBoolParameterSectionTemplate {
    /// Construct bool parameter template for `parameter` and `bool_channel`.
    pub fn new(
        parameter: FNiagaraVariableBase,
        bool_channel: FMovieSceneNiagaraBoolChannel,
    ) -> Self {
        Self {
            base: FMovieSceneNiagaraParameterSectionTemplate::new(parameter, Vec::new()),
            bool_channel,
        }
    }

    /// Evaluate animated `FNiagaraBool` (4-byte UE int: `-1` true, `0` false) (`GetAnimatedParameterValue`).
    pub fn get_animated_parameter_value(&self, frame: i32, current_value_data: &[u8]) -> Vec<u8> {
        if current_value_data.len() < 4 {
            return Vec::new();
        }
        let mut raw_val = i32::from_le_bytes([
            current_value_data[0],
            current_value_data[1],
            current_value_data[2],
            current_value_data[3],
        ]);
        let mut animated_bool = false;
        if self.bool_channel.evaluate(frame, &mut animated_bool) {
            raw_val = if animated_bool { -1 } else { 0 };
        }
        raw_val.to_le_bytes().to_vec()
    }
}
