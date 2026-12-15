use crate::delay::FDelay;
use crate::dsp::{self, FSinOsc2DRotation};
use crate::float_array_math;

/// A modulated short-delay flanger effect.
pub struct FFlanger {
    modulation_rate: f32,
    modulation_depth: f32,
    center_delay_msec: f32,
    mix_level: f32,
    delayed_signal_level: f32,
    non_delayed_signal_level: f32,
    delay_buffer: FDelay,
    scratch_buffer: Vec<f32>,
    delay_sample: f32,
    lfo: FSinOsc2DRotation,
    sample_rate: f32,
}

impl Default for FFlanger {
    /// Create an uninitialized flanger with the UE default settings.
    fn default() -> Self {
        let mix_level = 0.5;
        Self {
            modulation_rate: 0.5,
            modulation_depth: 0.5,
            center_delay_msec: 0.5,
            mix_level,
            delayed_signal_level: mix_level,
            non_delayed_signal_level: 1.0 - mix_level,
            delay_buffer: FDelay::new(),
            scratch_buffer: Vec::new(),
            delay_sample: 0.0,
            lfo: FSinOsc2DRotation::new(0.0),
            sample_rate: 48000.0,
        }
    }
}

impl FFlanger {
    /// Maximum delay line length in seconds.
    pub const MAX_DELAY_SEC: f32 = 5.0;
    /// Maximum modulation rate in hertz.
    pub const MAX_MODULATION_RATE: f32 = 20.0;
    /// Maximum center delay in milliseconds.
    pub const MAX_CENTER_DELAY: f32 = 20.0;

    /// Create an uninitialized flanger with the UE default settings.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the delay line for a sample rate.
    pub fn init(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.delay_buffer.init(sample_rate, Self::MAX_DELAY_SEC);
        self.delayed_signal_level = dsp::clamp(self.mix_level, 0.0, 1.0);
        self.non_delayed_signal_level = 1.0 - self.delayed_signal_level;
    }

    /// Set the LFO modulation rate in hertz.
    pub fn set_modulation_rate(&mut self, modulation_rate: f32) {
        let clamped = dsp::clamp(modulation_rate, 0.0, Self::MAX_MODULATION_RATE);
        if !dsp::is_nearly_equal(clamped, self.modulation_rate) {
            self.modulation_rate = clamped;
        }
    }

    /// Set the LFO modulation depth in milliseconds.
    pub fn set_modulation_depth(&mut self, modulation_depth: f32) {
        let clamped = dsp::clamp(modulation_depth, 0.0, self.center_delay_msec);
        if !dsp::is_nearly_equal(clamped, self.modulation_depth) {
            self.modulation_depth = clamped;
        }
    }

    /// Set the center delay in milliseconds.
    pub fn set_center_delay(&mut self, center_delay: f32) {
        let clamped = dsp::clamp(center_delay, 0.0, Self::MAX_CENTER_DELAY);
        if !dsp::is_nearly_equal(clamped, self.center_delay_msec) {
            self.center_delay_msec = clamped;
        }
    }

    /// Set the wet/dry mix level.
    pub fn set_mix_level(&mut self, mix_level: f32) {
        let clamped = dsp::clamp(mix_level, 0.0, 1.0);
        if !dsp::is_nearly_equal(clamped, self.mix_level) {
            self.mix_level = clamped;
            self.delayed_signal_level = self.mix_level;
            self.non_delayed_signal_level = 1.0 - self.delayed_signal_level;
        }
    }

    /// Process one buffer of samples through the flanger.
    pub fn process_audio(&mut self, in_buffer: &[f32], num_samples: usize, out_buffer: &mut [f32]) {
        assert!(
            num_samples <= in_buffer.len(),
            "Processed sample count exceeds input length"
        );
        assert!(
            out_buffer.len() >= in_buffer.len(),
            "Output buffer must be at least as long as the input"
        );
        if num_samples == 0 {
            return;
        }
        let mut delay_sample = [0.0f32];
        self.lfo.generate_buffer(
            self.sample_rate / num_samples as f32,
            self.modulation_rate,
            &mut delay_sample,
        );
        self.delay_sample = delay_sample[0];
        self.delay_buffer.set_eased_delay_msec(
            self.modulation_depth * self.delay_sample + self.center_delay_msec,
            true,
        );
        if self.scratch_buffer.len() != in_buffer.len() {
            self.scratch_buffer.clear();
            self.scratch_buffer.resize(in_buffer.len(), 0.0);
        }
        for (sample_index, sample) in in_buffer.iter().take(num_samples).enumerate() {
            self.scratch_buffer[sample_index] = self.delay_buffer.process_audio_sample(*sample);
        }
        float_array_math::array_weighted_sum(
            &self.scratch_buffer,
            self.delayed_signal_level,
            in_buffer,
            self.non_delayed_signal_level,
            out_buffer,
        );
    }
}
