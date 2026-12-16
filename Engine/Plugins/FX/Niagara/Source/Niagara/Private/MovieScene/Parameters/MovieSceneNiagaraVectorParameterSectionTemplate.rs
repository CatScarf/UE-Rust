use crate::compiled_data::FNiagaraVariableBase;
use crate::movie_scene_niagara_parameter_section_template::FMovieSceneNiagaraParameterSectionTemplate;

/// Float animation channel evaluating a single component (`FMovieSceneFloatChannel`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FMovieSceneNiagaraFloatChannel {
    pub default_value: Option<f32>,
    pub keys: Vec<(f64, f32)>,
}

impl FMovieSceneNiagaraFloatChannel {
    /// Evaluate channel at `time` via linear interpolation between sorted keys, or default value.
    pub fn evaluate(&self, time: f64, out_value: &mut f32) -> bool {
        if self.keys.is_empty() {
            if let Some(def) = self.default_value {
                *out_value = def;
                return true;
            }
            return false;
        }
        if time <= self.keys[0].0 {
            *out_value = self.keys[0].1;
            return true;
        }
        let last = self.keys.len() - 1;
        if time >= self.keys[last].0 {
            *out_value = self.keys[last].1;
            return true;
        }
        for pair in self.keys.windows(2) {
            let (t0, v0) = pair[0];
            let (t1, v1) = pair[1];
            if time >= t0 && time <= t1 {
                let dt = (t1 - t0).max(1e-12);
                let alpha = ((time - t0) / dt) as f32;
                *out_value = v0 + (v1 - v0) * alpha;
                return true;
            }
        }
        false
    }
}

/// Vector parameter MovieScene evaluation template matching `FMovieSceneNiagaraVectorParameterSectionTemplate`.
#[derive(Clone, Debug, Default)]
pub struct FMovieSceneNiagaraVectorParameterSectionTemplate {
    pub base: FMovieSceneNiagaraParameterSectionTemplate,
    pub vector_channels: [FMovieSceneNiagaraFloatChannel; 4],
    pub channels_used: i32,
}

impl FMovieSceneNiagaraVectorParameterSectionTemplate {
    /// Construct vector template copying `channels_used` channels matching UE constructor.
    pub fn new(
        parameter: FNiagaraVariableBase,
        channels: Vec<FMovieSceneNiagaraFloatChannel>,
        channels_used: i32,
    ) -> Self {
        let mut arr: [FMovieSceneNiagaraFloatChannel; 4] = Default::default();
        let count = (channels_used.clamp(0, 4) as usize).min(channels.len());
        arr[..count].clone_from_slice(&channels[..count]);
        let alt = if channels_used == 3 {
            vec!["NiagaraPosition".to_string()]
        } else {
            Vec::new()
        };
        Self {
            base: FMovieSceneNiagaraParameterSectionTemplate::new(parameter, alt),
            vector_channels: arr,
            channels_used,
        }
    }

    /// Evaluate animated 2/3/4-component vector or double-precision `NiagaraPosition` (`GetAnimatedParameterValue`).
    pub fn get_animated_parameter_value(
        &self,
        time: f64,
        target_parameter: &FNiagaraVariableBase,
        current_value_data: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        match self.channels_used {
            2 if current_value_data.len() >= 8 => {
                let mut v = [
                    read_f32(current_value_data, 0),
                    read_f32(current_value_data, 4),
                ];
                self.vector_channels[0].evaluate(time, &mut v[0]);
                self.vector_channels[1].evaluate(time, &mut v[1]);
                for c in v {
                    out.extend_from_slice(&c.to_le_bytes());
                }
            }
            3 if current_value_data.len() >= 12 => {
                let mut v = [
                    read_f32(current_value_data, 0),
                    read_f32(current_value_data, 4),
                    read_f32(current_value_data, 8),
                ];
                self.vector_channels[0].evaluate(time, &mut v[0]);
                self.vector_channels[1].evaluate(time, &mut v[1]);
                self.vector_channels[2].evaluate(time, &mut v[2]);
                if target_parameter.type_name == "NiagaraPosition" {
                    for c in v {
                        out.extend_from_slice(&(c as f64).to_le_bytes());
                    }
                } else {
                    for c in v {
                        out.extend_from_slice(&c.to_le_bytes());
                    }
                }
            }
            4 if current_value_data.len() >= 16 => {
                let mut v = [
                    read_f32(current_value_data, 0),
                    read_f32(current_value_data, 4),
                    read_f32(current_value_data, 8),
                    read_f32(current_value_data, 12),
                ];
                self.vector_channels[0].evaluate(time, &mut v[0]);
                self.vector_channels[1].evaluate(time, &mut v[1]);
                self.vector_channels[2].evaluate(time, &mut v[2]);
                self.vector_channels[3].evaluate(time, &mut v[3]);
                for c in v {
                    out.extend_from_slice(&c.to_le_bytes());
                }
            }
            _ => {}
        }
        out
    }

    /// Return alternate compatible Niagara types matching `GetAlternateParameterTypes`.
    pub fn get_alternate_parameter_types(&self) -> &'static [&'static str] {
        if self.channels_used == 3 {
            &["NiagaraPosition"]
        } else {
            &[]
        }
    }
}

/// Read a little-endian `f32` at `offset` from `bytes`.
fn read_f32(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}
