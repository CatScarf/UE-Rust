use crate::dsp::{self, FExponentialEase};
use crate::float_array_math;

const DELAY_RESET_FADE_LENGTH_SAMPLES: i32 = 64;

/// A circular buffer delay line with fractional sample interpolation.
pub struct FDelay {
    audio_buffer: Vec<f32>,
    audio_buffer_size: usize,
    pub(crate) read_index: usize,
    pub(crate) write_index: usize,
    sample_rate: f32,
    delay_in_samples: f32,
    max_buffer_length_samples: usize,
    ease_delay_msec: FExponentialEase,
    output_attenuation: f32,
    output_attenuation_db: f32,
    input_attenuation: f32,
    input_fade_gain_step: f32,
}

impl Default for FDelay {
    /// Create an uninitialized delay line with neutral attenuation.
    fn default() -> Self {
        Self {
            audio_buffer: Vec::new(),
            audio_buffer_size: 0,
            read_index: 0,
            write_index: 0,
            sample_rate: 0.0,
            delay_in_samples: 0.0,
            max_buffer_length_samples: 0,
            ease_delay_msec: FExponentialEase::new(0.0, 0.0001, dsp::KINDA_SMALL_NUMBER),
            output_attenuation: 1.0,
            output_attenuation_db: 0.0,
            input_attenuation: 1.0,
            input_fade_gain_step: 0.0,
        }
    }
}

impl FDelay {
    /// Create an uninitialized delay line with neutral attenuation.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the delay line and allocate its full maximum buffer.
    pub fn init(&mut self, sample_rate: f32, buffer_length_sec: f32) {
        self.sample_rate = sample_rate;
        self.max_buffer_length_samples = (buffer_length_sec * sample_rate) as usize + 1;
        self.audio_buffer_size = self.max_buffer_length_samples;
        self.reset();
    }

    /// Clear the delay buffer, reset indices and recompute the read position.
    pub fn reset(&mut self) {
        self.audio_buffer = vec![0.0; self.audio_buffer_size];
        self.write_index = 0;
        self.read_index = 0;
        self.update(true);
    }

    /// Clear the delay buffer with a short fade to avoid clicks.
    pub fn reset_with_fade(&mut self) {
        let mut num_samples_to_fade = (self.delay_in_samples - 1.0) as i32;
        if num_samples_to_fade > DELAY_RESET_FADE_LENGTH_SAMPLES {
            num_samples_to_fade = DELAY_RESET_FADE_LENGTH_SAMPLES;
        }
        if DELAY_RESET_FADE_LENGTH_SAMPLES == 0 || num_samples_to_fade < 2 {
            self.reset();
            return;
        }
        let num_samples_to_fade = num_samples_to_fade as usize;
        let read_region_split = self.write_index < self.read_index;
        self.input_fade_gain_step = 1.0 / num_samples_to_fade as f32;
        self.input_attenuation = -1.0 - self.input_fade_gain_step;
        let buffer_size = self.audio_buffer_size;
        if !read_region_split {
            let num_samples_to_zero =
                self.write_index as i32 - self.read_index as i32 - num_samples_to_fade as i32;
            let start = self.read_index;
            let end = start + num_samples_to_fade;
            float_array_math::array_fade_in_place(&mut self.audio_buffer[start..end], 1.0, 0.0);
            if num_samples_to_zero > 0 {
                let zero_start = end;
                let zero_end = zero_start + num_samples_to_zero as usize;
                self.audio_buffer[zero_start..zero_end].fill(0.0);
            }
            return;
        }
        let num_samples_to_zero =
            (buffer_size - self.read_index) + self.write_index - num_samples_to_fade;
        let read_region1_num = buffer_size - self.read_index;
        let read_region2_num = self.write_index;
        if num_samples_to_fade < read_region1_num {
            let zero_region1_size = num_samples_to_zero - read_region2_num;
            let zero_region2_size = num_samples_to_zero - zero_region1_size;
            let start = self.read_index;
            float_array_math::array_fade_in_place(
                &mut self.audio_buffer[start..start + num_samples_to_fade],
                1.0,
                0.0,
            );
            let zero1_start = start + num_samples_to_fade;
            let zero1_end = zero1_start + zero_region1_size;
            self.audio_buffer[zero1_start..zero1_end].fill(0.0);
            self.audio_buffer[..zero_region2_size].fill(0.0);
            return;
        }
        if num_samples_to_fade > read_region1_num {
            let fade_region1_size = buffer_size - self.read_index;
            let fade_region2_size = num_samples_to_fade - fade_region1_size;
            let zero_region_size = self.write_index - fade_region2_size;
            let mid_gain = fade_region2_size as f32 / num_samples_to_fade as f32;
            let start = self.read_index;
            float_array_math::array_fade_in_place(
                &mut self.audio_buffer[start..start + fade_region1_size],
                1.0,
                mid_gain,
            );
            float_array_math::array_fade_in_place(
                &mut self.audio_buffer[..fade_region2_size],
                mid_gain,
                0.0,
            );
            self.audio_buffer[fade_region2_size..fade_region2_size + zero_region_size].fill(0.0);
            return;
        }
        let start = self.read_index;
        float_array_math::array_fade_in_place(&mut self.audio_buffer[start..buffer_size], 1.0, 0.0);
        self.audio_buffer[..self.write_index].fill(0.0);
    }

    /// Set the delay length in milliseconds, clamped to the maximum.
    pub fn set_delay_msec(&mut self, delay_msec: f32) {
        let new_delay_in_samples = delay_msec * self.sample_rate * 0.001;
        let max_delay = self.max_buffer_length_samples.saturating_sub(1) as f32;
        self.delay_in_samples = new_delay_in_samples.min(max_delay);
        self.resize_if_needed(self.delay_in_samples as i32);
        self.update(true);
    }

    /// Set the delay length in samples, clamped to the maximum.
    pub fn set_delay_samples(&mut self, delay_samples: f32) {
        let max_delay = self.max_buffer_length_samples.saturating_sub(1) as f32;
        self.delay_in_samples = delay_samples.min(max_delay);
        self.resize_if_needed(self.delay_in_samples as i32);
        self.update(true);
    }

    /// Set a smoothly eased delay length in milliseconds.
    pub fn set_eased_delay_msec(&mut self, delay_msec: f32, is_init: bool) {
        let desired_delay_in_samples = delay_msec * self.sample_rate * 0.001;
        let max_delay = self.max_buffer_length_samples.saturating_sub(1) as f32;
        let target_delay_in_samples = desired_delay_in_samples.min(max_delay);
        if dsp::is_nearly_equal(target_delay_in_samples, desired_delay_in_samples) {
            self.set_delay_samples(target_delay_in_samples);
            return;
        }
        self.resize_if_needed(target_delay_in_samples as i32);
        self.ease_delay_msec.set_value(delay_msec, is_init);
        if is_init {
            self.delay_in_samples = target_delay_in_samples;
        }
        self.update(is_init);
    }

    /// Set the easing factor of the delay interpolation.
    pub fn set_ease_factor(&mut self, ease_factor: f32) {
        self.ease_delay_msec.set_ease_factor(ease_factor);
    }

    /// Set the output attenuation in decibels.
    pub fn set_output_attenuation_db(&mut self, attenuation_db: f32) {
        self.output_attenuation_db = attenuation_db;
        self.output_attenuation = 10.0f32.powf(self.output_attenuation_db / 20.0);
    }

    /// Return the active delay length in samples.
    pub fn get_delay_length_samples(&self) -> f32 {
        self.delay_in_samples
    }

    /// Read the current interpolated output without advancing indices.
    pub fn read(&self) -> f32 {
        if self.audio_buffer.is_empty() {
            return 0.0;
        }
        let yn = self.audio_buffer[self.read_index];
        let read_index_prev = if self.read_index == 0 {
            self.audio_buffer_size - 1
        } else {
            self.read_index - 1
        };
        let yn_prev = self.audio_buffer[read_index_prev];
        let fraction = self.delay_in_samples - self.delay_in_samples.trunc();
        dsp::lerp(yn, yn_prev, fraction)
    }

    /// Read the delay line at an arbitrary delay in milliseconds.
    pub fn read_delay_at(&self, read_msec: f32) -> f32 {
        if self.audio_buffer.is_empty() {
            return 0.0;
        }
        let read_at_delay_in_samples = read_msec * self.sample_rate / 1000.0;
        let mut read_at_read_index = self.write_index as i64 - read_at_delay_in_samples as i64;
        if read_at_read_index < 0 {
            read_at_read_index += self.audio_buffer_size as i64;
        }
        let read_at_read_index =
            read_at_read_index.rem_euclid(self.audio_buffer_size as i64) as usize;
        let yn = self.audio_buffer[read_at_read_index];
        let prev_index = if read_at_read_index == 0 {
            self.audio_buffer_size - 1
        } else {
            read_at_read_index - 1
        };
        let yn_prev = self.audio_buffer[prev_index];
        let fraction = read_at_delay_in_samples - read_at_delay_in_samples.trunc();
        dsp::lerp(yn, yn_prev, fraction)
    }

    /// Write one sample at the write index and return the interpolated output.
    fn write_to_buffer(&mut self, input: f32) {
        self.input_attenuation = (self.input_attenuation + self.input_fade_gain_step).min(1.0);
        let gain = self.input_attenuation.max(0.0);
        self.audio_buffer[self.write_index] = input * gain;
    }

    /// Advance the circular read and write indices.
    fn advance_indices(&mut self) {
        self.write_index += 1;
        if self.write_index >= self.audio_buffer_size {
            self.write_index = 0;
        }
        self.read_index += 1;
        if self.read_index >= self.audio_buffer_size {
            self.read_index = 0;
        }
    }

    /// Write a sample and advance the circular indices.
    pub fn write_delay_and_inc(&mut self, input: f32) {
        self.write_to_buffer(input);
        self.advance_indices();
    }

    /// Process one sample through the delay with attenuation.
    pub fn process_audio_sample(&mut self, input: f32) -> f32 {
        self.update(false);
        self.write_to_buffer(input);
        let yn = self.read();
        self.advance_indices();
        self.output_attenuation * yn
    }

    /// Process a buffer through the delay with attenuation.
    pub fn process_audio_buffer(&mut self, input: &[f32], output: &mut [f32]) {
        let count = input.len().min(output.len());
        for index in 0..count {
            self.update(false);
            self.write_to_buffer(input[index]);
            output[index] = self.output_attenuation * self.read();
            self.advance_indices();
        }
    }

    /// Recompute the read index from the eased or active delay length.
    pub fn update_internal(&mut self, force: bool) {
        self.update(force);
    }

    /// Recompute the read index from the eased or active delay length.
    fn update(&mut self, force: bool) {
        if self.audio_buffer_size == 0 {
            return;
        }
        if !self.ease_delay_msec.is_done() || force {
            if !self.ease_delay_msec.is_done() {
                self.delay_in_samples =
                    self.ease_delay_msec.get_next_value() * self.sample_rate * 0.001;
            }
            let max_delay = self.audio_buffer_size.saturating_sub(1) as f32;
            self.delay_in_samples = dsp::clamp(self.delay_in_samples, 0.0, max_delay);
            let mut read_index = self.write_index as i64 - self.delay_in_samples.trunc() as i64;
            if read_index < 0 {
                read_index += self.audio_buffer_size as i64;
            }
            let size = self.audio_buffer_size as i64;
            self.read_index = read_index.rem_euclid(size) as usize;
        }
    }

    /// Grow the circular buffer when a larger delay requires more storage.
    fn resize_if_needed(&mut self, new_num_samples: i32) {
        if new_num_samples <= 0
            || self.max_buffer_length_samples == 0
            || new_num_samples as usize <= self.audio_buffer_size
        {
            return;
        }
        let old_size = self.audio_buffer_size;
        let new_size = (old_size * 2).min(self.max_buffer_length_samples);
        if new_size <= old_size {
            return;
        }
        let mut new_buffer = vec![0.0; new_size];
        let old_buffer = std::mem::take(&mut self.audio_buffer);
        if self.read_index < self.write_index {
            new_buffer[..old_size].copy_from_slice(&old_buffer);
        } else {
            let pending = old_size - self.read_index + self.write_index;
            for offset in 0..pending {
                let index = (self.read_index + offset) % old_size;
                new_buffer[new_size - pending + offset] = old_buffer[index];
            }
            self.read_index = new_size - pending;
            self.write_index = 0;
        }
        self.audio_buffer = new_buffer;
        self.audio_buffer_size = new_size;
    }
}
