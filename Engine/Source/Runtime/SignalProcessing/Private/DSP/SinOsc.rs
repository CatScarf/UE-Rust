use std::f32::consts::PI;

const SMALL_NUMBER: f32 = 1.0e-8;

/// Direct-form sinusoid oscillator driven by feedback coefficients.
#[derive(Clone, Debug)]
pub struct FSineOsc {
    sample_rate: i32,
    frequency_hz: f32,
    b1: f32,
    b2: f32,
    yn_1: f32,
    yn_2: f32,
    scale: f32,
    add: f32,
}

impl Default for FSineOsc {
    /// Create an uninitialized 440 Hz oscillator.
    fn default() -> Self {
        Self {
            sample_rate: 0,
            frequency_hz: 440.0,
            b1: 0.0,
            b2: 0.0,
            yn_1: 0.0,
            yn_2: 0.0,
            scale: 1.0,
            add: 0.0,
        }
    }
}

impl FSineOsc {
    /// Create an uninitialized oscillator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create and initialize an oscillator.
    pub fn with_params(sample_rate: i32, frequency_hz: f32, scale: f32, add: f32) -> Self {
        let mut oscillator = Self::default();
        oscillator.init(sample_rate, frequency_hz, scale, add);
        oscillator
    }

    /// Initialize the oscillator sample rate, frequency, scale and offset.
    pub fn init(&mut self, sample_rate: i32, frequency_hz: f32, scale: f32, add: f32) {
        if sample_rate <= 0 || frequency_hz <= 0.0 {
            return;
        }
        self.scale = scale;
        self.add = add;
        self.sample_rate = sample_rate;
        self.frequency_hz = -1.0;
        self.set_frequency(frequency_hz);
    }

    /// Set the output scale.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
    }

    /// Set the output offset.
    pub fn set_add(&mut self, add: f32) {
        self.add = add;
    }

    /// Set the frequency and reseed the oscillator state without discontinuities.
    pub fn set_frequency(&mut self, frequency_hz: f32) {
        if self.sample_rate <= 0 || self.frequency_hz == frequency_hz {
            return;
        }
        self.frequency_hz = frequency_hz;
        let omega_t = 2.0 * PI * frequency_hz / self.sample_rate as f32;
        self.b1 = -2.0 * omega_t.cos();
        self.b2 = 1.0;
        self.yn_1 = self.yn_1.clamp(-1.0, 1.0);
        let omega_t_prev = self.yn_1.asin();
        let mut n = omega_t_prev / omega_t.max(SMALL_NUMBER);
        if self.yn_1 > self.yn_2 {
            n -= 1.0;
        } else {
            n += 1.0;
        }
        self.yn_2 = (n * omega_t).sin();
    }

    /// Return the current frequency in hertz.
    pub fn get_frequency(&self) -> f32 {
        self.frequency_hz
    }

    /// Generate the next sample.
    pub fn process_audio(&mut self) -> f32 {
        let yn = -self.b1 * self.yn_1 - self.b2 * self.yn_2;
        self.yn_2 = self.yn_1;
        self.yn_1 = yn;
        self.scale * yn + self.add
    }
}
