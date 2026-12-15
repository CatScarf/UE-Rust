use crate::dsp;

/// A simple one-pole low-pass filter.
pub struct FOnePoleLPF {
    cutoff_frequency: f32,
    b1: f32,
    a0: f32,
    z1: f32,
}

impl Default for FOnePoleLPF {
    /// Create a pass-through one-pole low-pass filter.
    fn default() -> Self {
        Self {
            cutoff_frequency: 0.0,
            b1: 0.0,
            a0: 1.0,
            z1: 0.0,
        }
    }
}

impl FOnePoleLPF {
    /// Create a pass-through one-pole low-pass filter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the filter feedback coefficient.
    pub fn set_g(&mut self, g: f32) {
        self.b1 = g;
        self.a0 = 1.0 - self.b1;
    }

    /// Reset the coefficient and delay state.
    pub fn reset(&mut self) {
        self.b1 = 0.0;
        self.a0 = 1.0;
        self.z1 = 0.0;
    }

    /// Set a normalized cutoff frequency in cycles per sample.
    pub fn set_frequency(&mut self, frequency: f32) {
        if !dsp::is_nearly_equal(frequency, self.cutoff_frequency) {
            self.cutoff_frequency = frequency;
            self.b1 = (-dsp::PI * self.cutoff_frequency).exp();
            self.a0 = 1.0 - self.b1;
        }
    }

    /// Filter one sample through the one-pole low-pass.
    pub fn process_audio_sample(&mut self, input_sample: f32) -> f32 {
        let yn = input_sample * self.a0 + self.b1 * self.z1;
        self.z1 = yn;
        yn
    }
}

/// A multi-channel one-pole low-pass filter sharing coefficients across channels.
pub struct FOnePoleLPFBank {
    z1: Vec<f32>,
    num_channels: usize,
    cutoff_frequency: f32,
    sample_rate: i32,
    b1: f32,
    a0: f32,
}

impl Default for FOnePoleLPFBank {
    /// Create a single-channel pass-through filter bank.
    fn default() -> Self {
        Self {
            z1: vec![0.0; 1],
            num_channels: 1,
            cutoff_frequency: -1.0,
            sample_rate: 0,
            b1: 0.0,
            a0: 1.0,
        }
    }
}

impl FOnePoleLPFBank {
    /// Create a single-channel pass-through filter bank.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the bank for a sample rate and channel count.
    pub fn init(&mut self, sample_rate: i32, num_channels: usize) {
        self.sample_rate = sample_rate;
        self.num_channels = num_channels;
        self.cutoff_frequency = -1.0;
        self.z1 = vec![0.0; num_channels];
        self.reset();
    }

    /// Set the filter feedback coefficient.
    pub fn set_g(&mut self, g: f32) {
        self.b1 = g;
        self.a0 = 1.0 - self.b1;
    }

    /// Clear delay memory without changing coefficients.
    pub fn clear_memory(&mut self) {
        self.z1.resize(self.num_channels, 0.0);
        self.z1.fill(0.0);
    }

    /// Reset the coefficient and delay state.
    pub fn reset(&mut self) {
        self.b1 = 0.0;
        self.a0 = 1.0;
        self.clear_memory();
    }

    /// Set the cutoff frequency in hertz.
    pub fn set_frequency(&mut self, frequency: f32) {
        if !dsp::is_nearly_equal(frequency, self.cutoff_frequency) {
            self.cutoff_frequency = frequency;
            let normalized_frequency =
                dsp::clamp(2.0 * frequency / self.sample_rate as f32, 0.0, 1.0);
            self.b1 = (-dsp::PI * normalized_frequency).exp();
            self.a0 = 1.0 - self.b1;
        }
    }

    /// Filter one interleaved frame through all channels.
    pub fn process_audio_frame(&mut self, input_frame: &[f32], output_frame: &mut [f32]) {
        for channel in 0..self.num_channels {
            let yn = input_frame[channel] * self.a0 + self.b1 * self.z1[channel];
            self.z1[channel] = yn;
            output_frame[channel] = yn;
        }
    }
}
