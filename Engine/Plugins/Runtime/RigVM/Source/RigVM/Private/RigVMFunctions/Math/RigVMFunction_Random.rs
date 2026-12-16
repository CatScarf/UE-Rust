/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f32 = 1.0e-8;

/// Deterministic UE 6 LCG float helper in [0, 1) matching FRigVMFunction_Random_Helper.
pub fn rig_vm_random_helper(seed: &mut i32) -> f32 {
    *seed = seed.wrapping_mul(196_314_165).wrapping_add(907_633_515);
    let temp_bits = 1.0f32.to_bits();
    let result_bits = (temp_bits & 0xff80_0000) | ((*seed as u32) & 0x007f_ffff);
    let result = f32::from_bits(result_bits);
    result - result.floor()
}

/// Seeded timed integer PRNG node matching UE 6 FRigVMFunction_RandomInt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionRandomInt {
    pub seed: i32,
    pub minimum: i32,
    pub maximum: i32,
    pub duration: f32,
    pub result: i32,
    pub last_result: i32,
    pub last_seed: i32,
    pub base_seed: i32,
    pub time_left: f32,
}

impl Default for FRigVMFunctionRandomInt {
    /// Construct with UE 6 defaults (Seed=217, Minimum=0, Maximum=1).
    fn default() -> Self {
        Self {
            seed: 217,
            minimum: 0,
            maximum: 1,
            duration: 0.0,
            result: 0,
            last_result: 0,
            last_seed: 0,
            base_seed: 0,
            time_left: 0.0,
        }
    }
}

impl FRigVMFunctionRandomInt {
    /// Generate a deterministic integer in [Minimum, Maximum] whenever TimeLeft <= 0.
    pub fn execute(&mut self, delta_time: f32) {
        if self.seed != self.base_seed {
            self.base_seed = self.seed;
            self.last_seed = self.seed;
        }
        self.time_left -= delta_time;
        if self.time_left > 0.0 {
            self.result = self.last_result;
            return;
        }
        self.last_seed = self
            .last_seed
            .wrapping_mul(196_314_165)
            .wrapping_add(907_633_515);
        let span = (self.maximum - self.minimum).max(0) as u32 + 1;
        self.result = self.minimum + ((self.last_seed as u32) % span) as i32;
        self.time_left = if self.duration < -SMALL_NUMBER {
            f32::MAX
        } else {
            self.duration
        };
        self.last_result = self.result;
    }
}

/// Seeded timed float PRNG node matching UE 6 FRigVMFunction_RandomFloat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionRandomFloat {
    pub seed: i32,
    pub minimum: f32,
    pub maximum: f32,
    pub duration: f32,
    pub result: f32,
    pub last_result: f32,
    pub last_seed: i32,
    pub base_seed: i32,
    pub time_left: f32,
}

impl Default for FRigVMFunctionRandomFloat {
    /// Construct with UE 6 defaults (Seed=217, Minimum=0, Maximum=1).
    fn default() -> Self {
        Self {
            seed: 217,
            minimum: 0.0,
            maximum: 1.0,
            duration: 0.0,
            result: 0.0,
            last_result: 0.0,
            last_seed: 0,
            base_seed: 0,
            time_left: 0.0,
        }
    }
}

impl FRigVMFunctionRandomFloat {
    /// Generate a deterministic float in [Minimum, Maximum] whenever TimeLeft <= 0.
    pub fn execute(&mut self, delta_time: f32) {
        if self.seed != self.base_seed {
            self.base_seed = self.seed;
            self.last_seed = self.seed;
        }
        self.time_left -= delta_time;
        if self.time_left > 0.0 {
            self.result = self.last_result;
            return;
        }
        let u = rig_vm_random_helper(&mut self.last_seed);
        self.result = self.minimum + (self.maximum - self.minimum) * u;
        self.time_left = if self.duration < -SMALL_NUMBER {
            f32::MAX
        } else {
            self.duration
        };
        self.last_result = self.result;
    }
}

/// Seeded timed 3D vector PRNG node matching UE 6 FRigVMFunction_RandomVector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionRandomVector {
    pub seed: i32,
    pub minimum: f32,
    pub maximum: f32,
    pub duration: f32,
    pub result: [f64; 3],
    pub last_result: [f64; 3],
    pub last_seed: i32,
    pub base_seed: i32,
    pub time_left: f32,
}

impl Default for FRigVMFunctionRandomVector {
    /// Construct with UE 6 defaults (Seed=217, Minimum=0, Maximum=1).
    fn default() -> Self {
        Self {
            seed: 217,
            minimum: 0.0,
            maximum: 1.0,
            duration: 0.0,
            result: [0.0; 3],
            last_result: [0.0; 3],
            last_seed: 0,
            base_seed: 0,
            time_left: 0.0,
        }
    }
}

impl FRigVMFunctionRandomVector {
    /// Generate a deterministic vector with components in [Minimum, Maximum].
    pub fn execute(&mut self, delta_time: f32) {
        if self.seed != self.base_seed {
            self.base_seed = self.seed;
            self.last_seed = self.seed;
        }
        self.time_left -= delta_time;
        if self.time_left > 0.0 {
            self.result = self.last_result;
            return;
        }
        for i in 0..3 {
            let u = rig_vm_random_helper(&mut self.last_seed);
            self.result[i] = f64::from(self.minimum + (self.maximum - self.minimum) * u);
        }
        self.time_left = if self.duration < -SMALL_NUMBER {
            f32::MAX
        } else {
            self.duration
        };
        self.last_result = self.result;
    }
}
