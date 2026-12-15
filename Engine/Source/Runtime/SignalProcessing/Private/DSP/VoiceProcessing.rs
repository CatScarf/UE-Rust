use crate::float_array_math;

/// Moving-average delay line that tracks the sum of absolute sample amplitudes.
pub struct FMovingAverager {
    audio_buffer: Vec<f32>,
    buffer_cursor: usize,
    accumulated_sum: f32,
}

impl Default for FMovingAverager {
    /// Create a one-sample moving averager.
    fn default() -> Self {
        Self::new(1)
    }
}

impl FMovingAverager {
    /// Create a moving averager with the requested sample count.
    pub fn new(num_samples: u32) -> Self {
        Self {
            audio_buffer: vec![0.0; num_samples.max(1) as usize],
            buffer_cursor: 0,
            accumulated_sum: 0.0,
        }
    }

    /// Process one sample and return the accumulated absolute amplitude sum.
    pub fn process_input(&mut self, input: f32, output: &mut f32) -> f32 {
        if self.audio_buffer.is_empty() {
            *output = 0.0;
            return self.accumulated_sum;
        }
        let index = self.buffer_cursor % self.audio_buffer.len();
        *output = self.audio_buffer[index];
        self.audio_buffer[index] = input;
        self.buffer_cursor = (index + 1) % self.audio_buffer.len();
        self.accumulated_sum += input.abs() - output.abs();
        self.accumulated_sum
    }

    /// Reset the buffer to a new sample count and clear the accumulated sum.
    pub fn set_num_samples(&mut self, num_samples: u32) {
        self.audio_buffer = vec![0.0; num_samples as usize];
        self.buffer_cursor = 0;
        self.accumulated_sum = 0.0;
    }
}

/// Four-lane vector moving averager used by silence detection.
pub struct FMovingVectorAverager {
    audio_buffer: Vec<[f32; 4]>,
    buffer_cursor: usize,
    accumulated_sum: [f32; 4],
}

impl Default for FMovingVectorAverager {
    /// Create a one-vector moving averager.
    fn default() -> Self {
        Self::new(4)
    }
}

impl FMovingVectorAverager {
    /// Create a vector moving averager; the sample count must be divisible by four.
    pub fn new(num_samples: u32) -> Self {
        assert!(
            num_samples.is_multiple_of(4),
            "NumSamples must be divisible by 4"
        );
        Self {
            audio_buffer: vec![[0.0; 4]; (num_samples / 4) as usize],
            buffer_cursor: 0,
            accumulated_sum: [0.0; 4],
        }
    }

    /// Process one four-sample vector and return the average absolute amplitude.
    pub fn process_audio(&mut self, input: [f32; 4], output: &mut [f32; 4]) -> f32 {
        if self.audio_buffer.is_empty() {
            *output = [0.0; 4];
            return 0.0;
        }
        let index = self.buffer_cursor % self.audio_buffer.len();
        *output = self.audio_buffer[index];
        self.audio_buffer[index] = input;
        self.buffer_cursor = (index + 1) % self.audio_buffer.len();
        for lane in 0..4 {
            self.accumulated_sum[lane] += input[lane].abs() - output[lane].abs();
        }
        let total = self.accumulated_sum.iter().sum::<f32>();
        total / (self.audio_buffer.len() * 4) as f32
    }
}

/// Buffered silence detector that releases audible audio and fades the tail.
pub struct FSilenceDetection {
    averager: FMovingVectorAverager,
    release_tau: f32,
    onset_threshold: f32,
    release_threshold: f32,
    current_amplitude: f32,
    b_onset_was_in_last_buffer: bool,
}

impl FSilenceDetection {
    /// Create a silence detector from thresholds and envelope durations.
    pub fn new(
        in_onset_threshold: f32,
        in_release_threshold: f32,
        in_attack_duration_in_samples: i32,
        in_release_duration_in_samples: i32,
    ) -> Self {
        let release_divisor = (in_release_duration_in_samples / 4) as f32;
        let release_tau = (-1.0 / release_divisor).exp();
        Self {
            averager: FMovingVectorAverager::new(in_attack_duration_in_samples.max(0) as u32),
            release_tau,
            onset_threshold: in_onset_threshold,
            release_threshold: in_release_threshold,
            current_amplitude: 0.0,
            b_onset_was_in_last_buffer: false,
        }
    }

    /// Process a block of interleaved four-sample vectors and return written samples.
    pub fn process_buffer(
        &mut self,
        in_audio: &[f32],
        out_audio: &mut [f32],
        num_samples: i32,
    ) -> i32 {
        let num_samples = num_samples.max(0) as usize;
        if num_samples == 0 {
            return 0;
        }
        let mut input_index = 0usize;
        if self.b_onset_was_in_last_buffer || self.current_amplitude > self.release_threshold {
            self.b_onset_was_in_last_buffer = false;
            while input_index + 4 <= num_samples {
                let input_vector = [
                    in_audio.get(input_index).copied().unwrap_or(0.0),
                    in_audio.get(input_index + 1).copied().unwrap_or(0.0),
                    in_audio.get(input_index + 2).copied().unwrap_or(0.0),
                    in_audio.get(input_index + 3).copied().unwrap_or(0.0),
                ];
                let mut output_vector = [0.0; 4];
                let instantaneous_amplitude = self
                    .averager
                    .process_audio(input_vector, &mut output_vector);
                self.current_amplitude = self.release_tau
                    * (self.current_amplitude - instantaneous_amplitude)
                    + instantaneous_amplitude;
                if let Some(slot) = out_audio.get_mut(input_index..input_index + 4) {
                    slot.copy_from_slice(&output_vector);
                }
                input_index += 4;
            }
            if self.current_amplitude < self.release_threshold {
                let fade_samples = num_samples.min(32);
                let offset = num_samples - fade_samples;
                if let Some(fade) = out_audio.get_mut(offset..num_samples) {
                    float_array_math::array_fade_in_place(fade, 1.0, 0.0);
                }
            }
            return num_samples as i32;
        }
        let mut out_sample_index = 0usize;
        let mut b_hit_threshold = false;
        let mut instantaneous_amplitude = 0.0;
        while input_index + 4 <= num_samples {
            let input_vector = [
                in_audio.get(input_index).copied().unwrap_or(0.0),
                in_audio.get(input_index + 1).copied().unwrap_or(0.0),
                in_audio.get(input_index + 2).copied().unwrap_or(0.0),
                in_audio.get(input_index + 3).copied().unwrap_or(0.0),
            ];
            let mut output_vector = [0.0; 4];
            instantaneous_amplitude = self
                .averager
                .process_audio(input_vector, &mut output_vector);
            if b_hit_threshold {
                if let Some(slot) = out_audio.get_mut(out_sample_index..out_sample_index + 4) {
                    slot.copy_from_slice(&output_vector);
                }
                out_sample_index += 4;
            } else {
                b_hit_threshold = instantaneous_amplitude > self.onset_threshold;
            }
            input_index += 4;
        }
        self.current_amplitude = instantaneous_amplitude;
        self.b_onset_was_in_last_buffer = b_hit_threshold;
        out_sample_index as i32
    }

    /// Set the onset threshold in linear gain.
    pub fn set_threshold(&mut self, in_threshold: f32) {
        self.onset_threshold = in_threshold;
    }

    /// Return the current amplitude estimate in linear gain.
    pub fn get_current_amplitude(&self) -> f32 {
        self.current_amplitude
    }
}

/// Slow adaptive gain control for voice-style leveling.
pub struct FSlowAdaptiveGainControl {
    peak_detector: FMovingAverager,
    gain_target: f32,
    previous_gain: f32,
    gain_min: f32,
    gain_max: f32,
}

impl FSlowAdaptiveGainControl {
    /// Create a gain control with a target, adaptive rate and output limits.
    pub fn new(
        in_gain_target: f32,
        in_adaptive_rate: i32,
        in_gain_min: f32,
        in_gain_max: f32,
    ) -> Self {
        Self {
            peak_detector: FMovingAverager::new(in_adaptive_rate.max(0) as u32),
            gain_target: in_gain_target,
            previous_gain: 1.0,
            gain_min: in_gain_min,
            gain_max: in_gain_max,
        }
    }

    /// Apply a smoothed gain to an in-place buffer and return the target gain.
    pub fn process_audio(
        &mut self,
        in_audio: &mut [f32],
        num_samples: i32,
        in_amplitude: f32,
    ) -> f32 {
        let mut peak_detector_output = 0.0f32;
        let estimated_peak = self
            .peak_detector
            .process_input(in_amplitude, &mut peak_detector_output);
        let target_gain = self.get_target_gain(estimated_peak);
        let count = num_samples.max(0) as usize;
        if let Some(slice) = in_audio.get_mut(..count) {
            float_array_math::array_fade_in_place(slice, self.previous_gain, target_gain);
        }
        self.previous_gain = target_gain;
        target_gain
    }

    /// Change the number of buffer callbacks used to adapt.
    pub fn set_adaptive_rate(&mut self, in_adaptive_rate: i32) {
        self.peak_detector
            .set_num_samples(in_adaptive_rate.max(0) as u32);
    }

    /// Compute the clamped target gain for one amplitude estimate.
    fn get_target_gain(&self, in_amplitude: f32) -> f32 {
        let unclamped_gain = self.gain_target / in_amplitude;
        unclamped_gain.clamp(self.gain_min, self.gain_max)
    }
}
