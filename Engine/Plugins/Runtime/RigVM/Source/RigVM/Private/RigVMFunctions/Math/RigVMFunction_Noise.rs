/// Deterministic 1D gradient Perlin noise in [-0.5, 0.5] matching UE FMath::PerlinNoise1D.
pub fn perlin_noise_1d(value: f32) -> f32 {
    let x0 = value.floor() as i32;
    let x1 = x0.wrapping_add(1);
    let dx0 = value - x0 as f32;
    let dx1 = dx0 - 1.0;
    let g0 = hash_grad_1d(x0);
    let g1 = hash_grad_1d(x1);
    let n0 = g0 * dx0;
    let n1 = g1 * dx1;
    let u = dx0 * dx0 * dx0 * (dx0 * (dx0 * 6.0 - 15.0) + 10.0);
    (n0 + (n1 - n0) * u) * 0.5
}

/// Map integer lattice point to a deterministic gradient in {-1.0, 1.0}.
fn hash_grad_1d(i: i32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x27d4_eb2d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    if (h & 1) == 0 { 1.0 } else { -1.0 }
}

/// 1D float Perlin noise generator matching UE 6 FRigVMFunction_NoiseFloat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionNoiseFloat {
    pub value: f32,
    pub speed: f32,
    pub frequency: f32,
    pub minimum: f32,
    pub maximum: f32,
    pub result: f32,
    pub time: f32,
}

impl Default for FRigVMFunctionNoiseFloat {
    /// Construct with UE 6 defaults (Frequency=1, Maximum=1).
    fn default() -> Self {
        Self {
            value: 0.0,
            speed: 0.0,
            frequency: 1.0,
            minimum: 0.0,
            maximum: 1.0,
            result: 0.0,
            time: 0.0,
        }
    }
}

impl FRigVMFunctionNoiseFloat {
    /// Sample Perlin noise mapped to [Minimum, Maximum] and advance Time by Speed * DeltaTime.
    pub fn execute(&mut self, delta_time: f32) {
        let noise = perlin_noise_1d(self.value * self.frequency + self.time) + 0.5;
        self.result = self.minimum + (self.maximum - self.minimum) * noise;
        self.time += self.speed * delta_time;
    }
}

/// 1D double Perlin noise generator matching UE 6 FRigVMFunction_NoiseDouble.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionNoiseDouble {
    pub value: f64,
    pub speed: f64,
    pub frequency: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub result: f64,
    pub time: f64,
}

impl Default for FRigVMFunctionNoiseDouble {
    /// Construct with UE 6 defaults (Frequency=1, Maximum=1).
    fn default() -> Self {
        Self {
            value: 0.0,
            speed: 0.0,
            frequency: 1.0,
            minimum: 0.0,
            maximum: 1.0,
            result: 0.0,
            time: 0.0,
        }
    }
}

impl FRigVMFunctionNoiseDouble {
    /// Sample Perlin noise mapped to [Minimum, Maximum] and advance Time by Speed * DeltaTime.
    pub fn execute(&mut self, delta_time: f64) {
        let noise = f64::from(perlin_noise_1d(
            (self.value * self.frequency + self.time) as f32,
        )) + 0.5;
        self.result = self.minimum + (self.maximum - self.minimum) * noise;
        self.time += self.speed * delta_time;
    }
}

/// 3D vector Perlin noise generator matching UE 6 FRigVMFunction_NoiseVector2.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionNoiseVector2 {
    pub value: [f64; 3],
    pub speed: [f64; 3],
    pub frequency: [f64; 3],
    pub minimum: f64,
    pub maximum: f64,
    pub result: [f64; 3],
    pub time: [f64; 3],
}

impl Default for FRigVMFunctionNoiseVector2 {
    /// Construct with UE 6 defaults (Frequency=(1,1,1), Maximum=1).
    fn default() -> Self {
        Self {
            value: [0.0; 3],
            speed: [0.0; 3],
            frequency: [1.0; 3],
            minimum: 0.0,
            maximum: 1.0,
            result: [0.0; 3],
            time: [0.0; 3],
        }
    }
}

impl FRigVMFunctionNoiseVector2 {
    /// Sample per-axis Perlin noise mapped to [Minimum, Maximum] and advance Time.
    pub fn execute(&mut self, delta_time: f32) {
        let dt = f64::from(delta_time);
        for i in 0..3 {
            let n = f64::from(perlin_noise_1d(
                (self.value[i] * self.frequency[i] + self.time[i]) as f32,
            )) + 0.5;
            self.result[i] = self.minimum + (self.maximum - self.minimum) * n;
            self.time[i] += self.speed[i] * dt;
        }
    }
}
