/// Readable input samples for the converter's typed processing paths.
trait FSampleRateInput {
    /// Return the number of stored samples across all channels.
    fn sample_count(&self) -> usize;

    /// Read one sample as float, applying int16 normalization when required.
    fn sample_value(&self, index: usize) -> f32;
}

impl FSampleRateInput for [f32] {
    /// Return the float sample count.
    fn sample_count(&self) -> usize {
        self.len()
    }

    /// Read one float sample.
    fn sample_value(&self, index: usize) -> f32 {
        self.get(index).copied().unwrap_or(0.0)
    }
}

impl FSampleRateInput for [i16] {
    /// Return the int16 sample count.
    fn sample_count(&self) -> usize {
        self.len()
    }

    /// Read one int16 sample normalized by 32767.
    fn sample_value(&self, index: usize) -> f32 {
        self.get(index).copied().unwrap_or(0) as f32 / 32767.0
    }
}

/// Linear sample rate converter with chunk-boundary interpolation state.
#[derive(Clone, Debug, Default)]
pub struct FSampleRateConverter {
    current_frame_index: usize,
    next_frame_index: usize,
    frame_alpha: f32,
    num_channels: usize,
    sample_rate_ratio: f32,
    target_sample_rate_ratio: f32,
    sample_ratio_delta: f32,
    num_sample_ratio_frame_ticks: i32,
    current_sample_ratio_frame_tick: i32,
    b_use_previous_chunk_frame: bool,
    previous_chunk_frame: Vec<f32>,
}

impl FSampleRateConverter {
    /// Create a converter with identity ratio and no channels.
    pub fn new() -> Self {
        Self {
            current_frame_index: 0,
            next_frame_index: 1,
            frame_alpha: 0.0,
            num_channels: 0,
            sample_rate_ratio: 1.0,
            target_sample_rate_ratio: 1.0,
            sample_ratio_delta: 0.0,
            num_sample_ratio_frame_ticks: 0,
            current_sample_ratio_frame_tick: 0,
            b_use_previous_chunk_frame: false,
            previous_chunk_frame: Vec::new(),
        }
    }

    /// Initialize the converter for a ratio and channel count.
    pub fn init(&mut self, sample_rate_ratio: f32, num_channels: usize) {
        self.current_frame_index = 0;
        self.next_frame_index = 1;
        self.frame_alpha = 0.0;
        self.set_sample_rate_ratio(sample_rate_ratio, 0);
        self.num_channels = num_channels;
        self.b_use_previous_chunk_frame = false;
        self.previous_chunk_frame.clear();
        self.previous_chunk_frame.resize(num_channels, 0.0);
    }

    /// Set the target sample rate ratio with an optional interpolation length.
    pub fn set_sample_rate_ratio(&mut self, sample_rate_ratio: f32, num_interpolation_frames: i32) {
        self.num_sample_ratio_frame_ticks = num_interpolation_frames.max(0);
        self.current_sample_ratio_frame_tick = 0;
        if self.num_sample_ratio_frame_ticks == 0 {
            self.sample_rate_ratio = sample_rate_ratio;
            self.target_sample_rate_ratio = self.sample_rate_ratio;
            self.sample_ratio_delta = 0.0;
        } else {
            self.sample_ratio_delta = (sample_rate_ratio - self.sample_rate_ratio)
                / self.num_sample_ratio_frame_ticks as f32;
            self.target_sample_rate_ratio = sample_rate_ratio;
        }
    }

    /// Process a float buffer chunk and append generated frames.
    pub fn process_chunk_f32(
        &mut self,
        input: &[f32],
        requested_frames: usize,
        output: &mut Vec<f32>,
    ) -> usize {
        self.process_chunk_impl(input, requested_frames, output)
    }

    /// Process an int16 buffer chunk and append generated frames.
    pub fn process_chunk_i16(
        &mut self,
        input: &[i16],
        requested_frames: usize,
        output: &mut Vec<f32>,
    ) -> usize {
        self.process_chunk_impl(input, requested_frames, output)
    }

    /// Process an entire float buffer.
    pub fn process_full_buffer_f32(&mut self, input: &[f32], output: &mut Vec<f32>) -> usize {
        if self.num_channels == 0 {
            return 0;
        }
        let num_frames = input.len() / self.num_channels;
        self.process_chunk_f32(input, num_frames, output)
    }

    /// Process an entire int16 buffer.
    pub fn process_full_buffer_i16(&mut self, input: &[i16], output: &mut Vec<f32>) -> usize {
        if self.num_channels == 0 {
            return 0;
        }
        let num_frames = input.len() / self.num_channels;
        self.process_chunk_i16(input, num_frames, output)
    }

    /// Process a chunk using either float or int16 input storage.
    fn process_chunk_impl<T: FSampleRateInput + ?Sized>(
        &mut self,
        input: &T,
        requested_frames: usize,
        output: &mut Vec<f32>,
    ) -> usize {
        output.clear();
        if self.num_channels == 0 || input.sample_count() < self.num_channels {
            return 0;
        }
        let num_input_frames = input.sample_count() / self.num_channels;
        let _frames_to_process = num_input_frames.min(requested_frames);
        let mut num_frames_generated = 0usize;
        while self.next_frame_index < num_input_frames {
            for channel in 0..self.num_channels {
                let current_sample = if self.b_use_previous_chunk_frame {
                    self.previous_chunk_frame
                        .get(channel)
                        .copied()
                        .unwrap_or(0.0)
                } else {
                    let current_index = self.num_channels * self.current_frame_index + channel;
                    input.sample_value(current_index)
                };
                let next_index = self.num_channels * self.next_frame_index + channel;
                let next_sample = input.sample_value(next_index);
                output.push(current_sample + (next_sample - current_sample) * self.frame_alpha);
            }
            num_frames_generated += 1;
            self.frame_alpha += self.sample_rate_ratio;
            if self.current_sample_ratio_frame_tick < self.num_sample_ratio_frame_ticks {
                self.sample_rate_ratio += self.sample_ratio_delta;
                self.current_sample_ratio_frame_tick += 1;
            } else {
                self.sample_rate_ratio = self.target_sample_rate_ratio;
            }
            let frame_alpha_rounded = self.frame_alpha as i32;
            if frame_alpha_rounded > 0 {
                self.b_use_previous_chunk_frame = false;
                self.current_frame_index += frame_alpha_rounded as usize;
                self.next_frame_index = self.current_frame_index + 1;
                self.frame_alpha -= frame_alpha_rounded as f32;
            }
        }
        if self.current_frame_index < num_input_frames && self.next_frame_index >= num_input_frames
        {
            self.b_use_previous_chunk_frame = true;
            for channel in 0..self.num_channels {
                self.previous_chunk_frame[channel] = input.sample_value(self.current_frame_index);
            }
        }
        if self.current_frame_index >= num_input_frames {
            self.current_frame_index -= num_input_frames;
            self.next_frame_index = self.current_frame_index + 1;
        }
        num_frames_generated
    }
}
