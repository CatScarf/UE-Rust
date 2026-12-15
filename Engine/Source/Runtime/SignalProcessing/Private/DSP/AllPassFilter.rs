use crate::delay::FDelay;

/// An all-pass delay filter using a feedback/feedforward gain coefficient.
pub struct FDelayAPF {
    delay: FDelay,
    g: f32,
}

impl Default for FDelayAPF {
    /// Create an uninitialized all-pass delay with zero gain.
    fn default() -> Self {
        Self {
            delay: FDelay::new(),
            g: 0.0,
        }
    }
}

impl FDelayAPF {
    /// Create an uninitialized all-pass delay with zero gain.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the underlying delay line.
    pub fn init(&mut self, sample_rate: f32, buffer_length_sec: f32) {
        self.delay.init(sample_rate, buffer_length_sec);
    }

    /// Set the delay length in milliseconds.
    pub fn set_delay_msec(&mut self, delay_msec: f32) {
        self.delay.set_delay_msec(delay_msec);
    }

    /// Set the delay length in samples.
    pub fn set_delay_samples(&mut self, delay_samples: f32) {
        self.delay.set_delay_samples(delay_samples);
    }

    /// Set the all-pass feedback/feedforward gain.
    pub fn set_g(&mut self, g: f32) {
        self.g = g;
    }

    /// Return the all-pass gain.
    pub fn get_g(&self) -> f32 {
        self.g
    }

    /// Reset the delay line memory.
    pub fn reset(&mut self) {
        self.delay.reset();
    }

    /// Read the delay line at an arbitrary delay in milliseconds.
    pub fn read_delay_at(&self, read_msec: f32) -> f32 {
        self.delay.read_delay_at(read_msec)
    }

    /// Process one sample through the all-pass delay.
    pub fn process_audio_sample(&mut self, input_sample: f32) -> f32 {
        let wn_d = self.delay.read();
        if self.delay.read_index == self.delay.write_index {
            self.delay.write_delay_and_inc(input_sample);
            return input_sample;
        }
        let wn = input_sample + self.g * wn_d;
        let yn = -self.g * wn + wn_d;
        self.delay.write_delay_and_inc(wn);
        yn
    }
}
