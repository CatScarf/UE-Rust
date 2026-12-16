use crate::rig_vm_math_library as math_lib;
use ue_core::transform::{FQuat, FTransform};

/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f64 = 1.0e-8;

/// Float frame-delta tracker matching UE 6 FRigVMFunction_DeltaFromPreviousFloat.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionDeltaFromPreviousFloat {
    pub value: f32,
    pub delta: f32,
    pub previous_value: f32,
    pub cache: f32,
    pub is_initialized: bool,
}

impl FRigVMFunctionDeltaFromPreviousFloat {
    /// Compute Delta = Cache - Value and update Cache when |DeltaTime| > SMALL_NUMBER.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.delta = 0.0;
            self.previous_value = self.value;
            self.cache = self.value;
            self.is_initialized = true;
        }
        self.previous_value = self.cache;
        self.delta = self.cache - self.value;
        if delta_time.abs() > SMALL_NUMBER {
            self.cache = self.value;
        }
    }
}

/// Vector frame-delta tracker matching UE 6 FRigVMFunction_DeltaFromPreviousVector.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionDeltaFromPreviousVector {
    pub value: [f64; 3],
    pub delta: [f64; 3],
    pub previous_value: [f64; 3],
    pub cache: [f64; 3],
    pub is_initialized: bool,
}

impl FRigVMFunctionDeltaFromPreviousVector {
    /// Compute Delta = Cache - Value and update Cache when |DeltaTime| > SMALL_NUMBER.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.delta = [0.0; 3];
            self.previous_value = self.value;
            self.cache = self.value;
            self.is_initialized = true;
        }
        self.previous_value = self.cache;
        self.delta = math_lib::vec3_sub(self.cache, self.value);
        if delta_time.abs() > SMALL_NUMBER {
            self.cache = self.value;
        }
    }
}

/// Quaternion frame-delta tracker matching UE 6 FRigVMFunction_DeltaFromPreviousQuat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionDeltaFromPreviousQuat {
    pub value: FQuat,
    pub delta: FQuat,
    pub previous_value: FQuat,
    pub cache: FQuat,
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionDeltaFromPreviousQuat {
    /// Construct with identity quaternions matching UE 6.
    fn default() -> Self {
        let id = FQuat([0.0, 0.0, 0.0, 1.0]);
        Self {
            value: id,
            delta: id,
            previous_value: id,
            cache: id,
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionDeltaFromPreviousQuat {
    /// Compute Delta = Cache^-1 * Value and update Cache when |DeltaTime| > SMALL_NUMBER.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.delta = FQuat([0.0, 0.0, 0.0, 1.0]);
            self.previous_value = self.value;
            self.cache = self.value;
            self.is_initialized = true;
        }
        self.previous_value = self.cache;
        self.delta = math_lib::quat_mul(math_lib::quat_inverse(self.cache), self.value);
        if delta_time.abs() > SMALL_NUMBER {
            self.cache = self.value;
        }
    }
}

/// Transform frame-delta tracker matching UE 6 FRigVMFunction_DeltaFromPreviousTransform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionDeltaFromPreviousTransform {
    pub value: FTransform,
    pub delta: FTransform,
    pub previous_value: FTransform,
    pub cache: FTransform,
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionDeltaFromPreviousTransform {
    /// Construct with identity transforms matching UE 6.
    fn default() -> Self {
        let id = FTransform::identity();
        Self {
            value: id,
            delta: id,
            previous_value: id,
            cache: id,
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionDeltaFromPreviousTransform {
    /// Compute Delta = Value.GetRelativeTransform(Cache) and update Cache on non-zero dt.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.delta = FTransform::identity();
            self.previous_value = self.value;
            self.cache = self.value;
            self.is_initialized = true;
        }
        self.previous_value = self.cache;
        self.delta = math_lib::transform_get_relative(&self.value, &self.cache);
        if delta_time.abs() > SMALL_NUMBER {
            self.cache = self.value;
        }
    }
}
