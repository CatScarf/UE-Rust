/// The legacy second-order biquad filter structure with externally computed coefficients.
#[derive(Clone, Copy, Debug)]
pub struct FBiquad {
    pub a0: f32,
    pub a1: f32,
    pub a2: f32,
    pub b1: f32,
    pub b2: f32,
    x_z1: f32,
    x_z2: f32,
    y_z1: f32,
    y_z2: f32,
}

impl Default for FBiquad {
    /// Create an identity biquad with cleared delay state.
    fn default() -> Self {
        Self {
            a0: 1.0,
            a1: 0.0,
            a2: 0.0,
            b1: 0.0,
            b2: 0.0,
            x_z1: 0.0,
            x_z2: 0.0,
            y_z1: 0.0,
            y_z2: 0.0,
        }
    }
}

impl FBiquad {
    /// Create an identity biquad with cleared delay state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Process one sample with the direct-form biquad difference equation.
    pub fn process_audio(&mut self, sample: f32) -> f32 {
        let output = self.a0 * sample + self.a1 * self.x_z1 + self.a2 * self.x_z2
            - self.b1 * self.y_z1
            - self.b2 * self.y_z2;
        self.y_z2 = self.y_z1;
        self.y_z1 = output;
        self.x_z2 = self.x_z1;
        self.x_z1 = sample;
        output
    }

    /// Flush the input and output delay state.
    pub fn reset(&mut self) {
        self.x_z1 = 0.0;
        self.x_z2 = 0.0;
        self.y_z1 = 0.0;
        self.y_z2 = 0.0;
    }
}
