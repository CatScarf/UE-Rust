#![allow(clippy::excessive_precision)]
use std::time::{SystemTime, UNIX_EPOCH};

/// Seed a default random stream from the current wall clock time.
fn default_seed() -> i32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as i32)
        .unwrap_or(0)
}

/// A small FRandomStream-compatible generator matching the UE LCG sequence.
#[derive(Clone, Copy)]
struct RandomStream {
    seed: u32,
}

impl RandomStream {
    /// Construct a random stream from an initial seed.
    fn new(seed: i32) -> Self {
        Self { seed: seed as u32 }
    }

    /// Advance the LCG seed and return a fraction in [0, 1).
    fn get_fraction(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(196_314_165)
            .wrapping_add(907_633_515);
        let bits = 0x3F80_0000u32 | (self.seed >> 9);
        f32::from_bits(bits) - 1.0
    }
}

/// A flat-spectrum white noise generator.
pub struct FWhiteNoise {
    random_stream: RandomStream,
}

impl Default for FWhiteNoise {
    /// Create a white noise generator seeded from the current time.
    fn default() -> Self {
        Self::new(default_seed())
    }
}

impl FWhiteNoise {
    /// Create a white noise generator from an explicit seed.
    pub fn new(random_seed: i32) -> Self {
        Self {
            random_stream: RandomStream::new(random_seed),
        }
    }

    /// Generate the next white-noise sample in [-1, 1).
    pub fn generate(&mut self) -> f32 {
        (self.random_stream.get_fraction() * 2.0) - 1.0
    }

    /// Generate the next white-noise sample with scale and offset.
    pub fn generate_scaled(&mut self, scale: f32, add: f32) -> f32 {
        self.generate() * scale + add
    }
}

/// A one-over-frequency pink noise generator.
pub struct FPinkNoise {
    noise: FWhiteNoise,
    x_z: [f32; 4],
    y_z: [f32; 4],
    a0: f32,
}

impl Default for FPinkNoise {
    /// Create a pink noise generator seeded from the current time.
    fn default() -> Self {
        Self::new(default_seed())
    }
}

impl FPinkNoise {
    /// Create a pink noise generator from an explicit seed.
    pub fn new(random_seed: i32) -> Self {
        Self {
            noise: FWhiteNoise::new(random_seed),
            x_z: [0.0; 4],
            y_z: [0.0; 4],
            a0: 1.0,
        }
    }

    /// Set the legacy filter gain value.
    pub fn set_filter_gain(&mut self, filter_gain: f32) {
        self.a0 = filter_gain;
    }

    /// Return the legacy filter gain value.
    pub fn get_filter_gain(&self) -> f32 {
        self.a0
    }

    /// Generate the next pink-noise sample.
    pub fn generate(&mut self) -> f32 {
        const A: [f32; 3] = [-2.494_956_002, 2.017_265_875, -0.522_189_4];
        const B: [f32; 4] = [0.049_922_035, -0.095_993_537, 0.050_612_699, -0.004_408_786];
        self.x_z[0] = self.noise.generate();
        let yn = self.x_z[0] * B[0] + self.x_z[1] * B[1] + self.x_z[2] * B[2] + self.x_z[3] * B[3]
            - self.y_z[0] * A[0]
            - self.y_z[1] * A[1]
            - self.y_z[2] * A[2];
        self.x_z[3] = self.x_z[2];
        self.x_z[2] = self.x_z[1];
        self.x_z[1] = self.x_z[0];
        self.y_z[3] = self.y_z[2];
        self.y_z[2] = self.y_z[1];
        self.y_z[1] = self.y_z[0];
        self.y_z[0] = yn;
        yn
    }
}
