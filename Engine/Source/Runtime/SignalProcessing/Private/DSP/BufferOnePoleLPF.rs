use crate::dsp;

/// A simple one-pole low-pass filter operating on whole buffers.
pub struct FBufferOnePoleLPF {
    cutoff_frequency: f32,
    b1: f32,
    a0: f32,
    z1: f32,
}

impl Default for FBufferOnePoleLPF {
    /// Create a pass-through one-pole filter.
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl FBufferOnePoleLPF {
    /// Create a one-pole filter with the given feedback coefficient.
    pub fn new(g: f32) -> Self {
        let mut filter = Self {
            cutoff_frequency: 0.0,
            b1: 0.0,
            a0: 1.0,
            z1: 0.0,
        };
        filter.set_g(g);
        filter
    }

    /// Set the low-pass feedback coefficient.
    pub fn set_g(&mut self, g: f32) {
        self.b1 = g;
        self.a0 = 1.0 - self.b1;
    }

    /// Reset the coefficient and the one-sample delay.
    pub fn reset(&mut self) {
        self.set_g(0.0);
        self.flush_audio();
    }

    /// Clear the one-sample delay without changing coefficients.
    pub fn flush_audio(&mut self) {
        self.z1 = 0.0;
    }

    /// Set a normalized cutoff frequency in cycles per sample.
    pub fn set_frequency(&mut self, frequency: f32) {
        if !dsp::is_nearly_equal(frequency, self.cutoff_frequency) {
            self.cutoff_frequency = frequency;
            self.set_g((-dsp::PI * self.cutoff_frequency).exp());
        }
    }

    /// Filter a complete input buffer into an output buffer.
    pub fn process_audio(&mut self, in_samples: &[f32], out_samples: &mut [f32]) {
        assert!(
            out_samples.len() >= in_samples.len(),
            "Output buffer must be at least as long as the input"
        );
        if in_samples.is_empty() {
            return;
        }
        out_samples[0] = in_samples[0] * self.a0 + self.b1 * self.z1;
        for index in 1..in_samples.len() {
            out_samples[index] = in_samples[index] * self.a0 + self.b1 * out_samples[index - 1];
        }
        self.z1 = out_samples[in_samples.len() - 1];
    }
}
