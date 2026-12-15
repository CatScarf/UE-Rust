use std::collections::BTreeMap;

/// Input channel format for a converter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FInputFormat {
    pub num_channels: i32,
}

/// Output channel format for a converter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FOutputFormat {
    pub num_channels: i32,
}

/// Interface for deinterleaved channel format converters.
pub trait IChannelFormatConverter {
    /// Return the input format handled by this converter.
    fn get_input_format(&self) -> &FInputFormat;

    /// Return the output format handled by this converter.
    fn get_output_format(&self) -> &FOutputFormat;

    /// Convert one block of deinterleaved audio.
    fn process_audio(&mut self, in_buffers: &[Vec<f32>], out_buffers: &mut Vec<Vec<f32>>);
}

/// One input-to-output channel mix gain.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FChannelMixEntry {
    pub input_channel_index: i32,
    pub output_channel_index: i32,
    pub gain: f32,
}

#[derive(Clone, Copy, Debug)]
struct FOutputGainState {
    gain: f32,
    next_gain: f32,
    b_fade_to_next_gain: bool,
}

impl Default for FOutputGainState {
    /// Create the default unity output gain state.
    fn default() -> Self {
        Self {
            gain: 1.0,
            next_gain: 0.0,
            b_fade_to_next_gain: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct FChannelMixState {
    entry: FChannelMixEntry,
    b_fade_to_next_gain: bool,
    next_gain: f32,
}

/// Mixing-matrix channel format converter.
pub struct FBaseChannelFormatConverter {
    input_format: FInputFormat,
    output_format: FOutputFormat,
    output_gain_state: FOutputGainState,
    channel_mix_states: BTreeMap<(i32, i32), FChannelMixState>,
    num_frames_per_call: i32,
}

impl FBaseChannelFormatConverter {
    /// Create a converter with validated formats and initial mix entries.
    pub fn create_base_format_converter(
        in_input_format: FInputFormat,
        in_output_format: FOutputFormat,
        in_mix_entries: &[FChannelMixEntry],
        in_num_frames_per_call: i32,
    ) -> Option<Self> {
        if in_input_format.num_channels < 1
            || in_output_format.num_channels < 1
            || in_num_frames_per_call < 1
        {
            return None;
        }
        let mut converter = Self {
            input_format: in_input_format,
            output_format: in_output_format,
            output_gain_state: FOutputGainState::default(),
            channel_mix_states: BTreeMap::new(),
            num_frames_per_call: in_num_frames_per_call,
        };
        for entry in in_mix_entries {
            converter.set_mix_gain_entry(*entry, false);
        }
        Some(converter)
    }

    /// Return the input format.
    pub fn get_input_format(&self) -> &FInputFormat {
        &self.input_format
    }

    /// Return the output format.
    pub fn get_output_format(&self) -> &FOutputFormat {
        &self.output_format
    }

    /// Set the global output gain with optional one-block fade.
    pub fn set_output_gain(&mut self, in_output_gain: f32, b_fade_to_gain: bool) {
        self.output_gain_state.b_fade_to_next_gain = b_fade_to_gain;
        if b_fade_to_gain {
            self.output_gain_state.next_gain = in_output_gain;
        } else {
            self.output_gain_state.gain = in_output_gain;
        }
    }

    /// Set one input/output mix gain from an entry.
    pub fn set_mix_gain_entry(&mut self, in_entry: FChannelMixEntry, b_fade_to_gain: bool) {
        self.set_mix_gain(
            in_entry.input_channel_index,
            in_entry.output_channel_index,
            in_entry.gain,
            b_fade_to_gain,
        );
    }

    /// Set one input/output mix gain with optional one-block fade.
    pub fn set_mix_gain(
        &mut self,
        in_input_channel_index: i32,
        in_output_channel_index: i32,
        in_gain: f32,
        b_fade_to_gain: bool,
    ) {
        if !(0..self.input_format.num_channels).contains(&in_input_channel_index)
            || !(0..self.output_format.num_channels).contains(&in_output_channel_index)
        {
            return;
        }
        let key = (in_input_channel_index, in_output_channel_index);
        if in_gain == 0.0 && !b_fade_to_gain {
            self.channel_mix_states.remove(&key);
            return;
        }
        let state = self
            .channel_mix_states
            .entry(key)
            .or_insert_with(|| FChannelMixState {
                entry: FChannelMixEntry {
                    input_channel_index: in_input_channel_index,
                    output_channel_index: in_output_channel_index,
                    gain: 0.0,
                },
                b_fade_to_next_gain: false,
                next_gain: 0.0,
            });
        state.b_fade_to_next_gain = b_fade_to_gain;
        if b_fade_to_gain {
            state.next_gain = in_gain;
        } else {
            state.entry.gain = in_gain;
        }
    }

    /// Return the target gain for one mix entry.
    pub fn get_target_mix_gain(
        &self,
        in_input_channel_index: i32,
        in_output_channel_index: i32,
    ) -> f32 {
        self.channel_mix_states
            .get(&(in_input_channel_index, in_output_channel_index))
            .map(|state| {
                if state.b_fade_to_next_gain {
                    state.next_gain
                } else {
                    state.entry.gain
                }
            })
            .unwrap_or(0.0)
    }

    /// Return the target global output gain.
    pub fn get_target_output_gain(&self) -> f32 {
        if self.output_gain_state.b_fade_to_next_gain {
            self.output_gain_state.next_gain
        } else {
            self.output_gain_state.gain
        }
    }

    /// Convert one block and advance gain fades.
    pub fn process_audio(&mut self, in_buffers: &[Vec<f32>], out_buffers: &mut Vec<Vec<f32>>) {
        assert_eq!(
            in_buffers.len(),
            self.input_format.num_channels as usize,
            "Input channel count does not match converter format"
        );
        while out_buffers.len() < self.output_format.num_channels.max(0) as usize {
            out_buffers.push(Vec::new());
        }
        for output in out_buffers
            .iter_mut()
            .take(self.output_format.num_channels.max(0) as usize)
        {
            output.clear();
            output.resize(self.num_frames_per_call.max(0) as usize, 0.0);
        }
        let mut entries_to_remove = Vec::new();
        for (&key, state) in &mut self.channel_mix_states {
            let input_index = state.entry.input_channel_index as usize;
            let output_index = state.entry.output_channel_index as usize;
            let Some(input_buffer) = in_buffers.get(input_index) else {
                continue;
            };
            if input_buffer.len() != self.num_frames_per_call as usize {
                continue;
            }
            let Some(output_buffer) = out_buffers.get_mut(output_index) else {
                continue;
            };
            if output_buffer.len() != self.num_frames_per_call as usize {
                continue;
            }
            let initial_gain = state.entry.gain * self.output_gain_state.gain;
            let final_mix_gain = if state.b_fade_to_next_gain {
                state.next_gain
            } else {
                state.entry.gain
            };
            let final_output_gain = if self.output_gain_state.b_fade_to_next_gain {
                self.output_gain_state.next_gain
            } else {
                self.output_gain_state.gain
            };
            let final_gain = final_mix_gain * final_output_gain;
            if (initial_gain - final_gain).abs() <= 1.0e-6f32 {
                array_multiply_add_in_place(input_buffer, final_gain, output_buffer);
            } else {
                array_lerp_add_in_place(input_buffer, initial_gain, final_gain, output_buffer);
            }
            if state.b_fade_to_next_gain {
                state.b_fade_to_next_gain = false;
                state.entry.gain = state.next_gain;
                if state.entry.gain == 0.0 {
                    entries_to_remove.push(key);
                }
            }
        }
        if self.output_gain_state.b_fade_to_next_gain {
            self.output_gain_state.gain = self.output_gain_state.next_gain;
            self.output_gain_state.b_fade_to_next_gain = false;
        }
        for key in entries_to_remove {
            self.channel_mix_states.remove(&key);
        }
    }
}

impl IChannelFormatConverter for FBaseChannelFormatConverter {
    /// Return the input format.
    fn get_input_format(&self) -> &FInputFormat {
        &self.input_format
    }

    /// Return the output format.
    fn get_output_format(&self) -> &FOutputFormat {
        &self.output_format
    }

    /// Convert one block of deinterleaved audio.
    fn process_audio(&mut self, in_buffers: &[Vec<f32>], out_buffers: &mut Vec<Vec<f32>>) {
        FBaseChannelFormatConverter::process_audio(self, in_buffers, out_buffers);
    }
}

/// Add a constant gain times the input to the output accumulator.
fn array_multiply_add_in_place(input: &[f32], multiplier: f32, output: &mut [f32]) {
    if multiplier == 0.0 {
        return;
    }
    for (output_sample, input_sample) in output.iter_mut().zip(input.iter()) {
        *output_sample += *input_sample * multiplier;
    }
}

/// Add a linearly changing gain times the input to the output accumulator.
fn array_lerp_add_in_place(
    input: &[f32],
    start_multiplier: f32,
    end_multiplier: f32,
    output: &mut [f32],
) {
    let num = input.len().min(output.len());
    if num == 0 {
        return;
    }
    let delta = (end_multiplier - start_multiplier) / (num as f32 - 1.0).max(1.0);
    let mut multiplier = start_multiplier;
    for index in 0..num {
        output[index] += input[index] * multiplier;
        multiplier += delta;
    }
}
