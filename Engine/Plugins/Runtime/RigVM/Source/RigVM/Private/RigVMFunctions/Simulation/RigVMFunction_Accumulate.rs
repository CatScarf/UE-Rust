use crate::rig_vm_math_library as math_lib;
use ue_core::transform::{FQuat, FTransform};

/// Float additive accumulator matching UE 6 FRigVMFunction_AccumulateFloatAdd.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateFloatAdd {
    pub increment: f32,
    pub initial_value: f32,
    pub integrate_delta_time: bool,
    pub result: f32,
    pub accumulated_value: f32,
    pub is_initialized: bool,
}

impl FRigVMFunctionAccumulateFloatAdd {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Add Increment (optionally scaled by DeltaTime) to AccumulatedValue.
    pub fn execute(&mut self, delta_time: f32) {
        if !self.is_initialized {
            self.accumulated_value = self.initial_value;
            self.result = self.initial_value;
            self.is_initialized = true;
        }
        let step = if self.integrate_delta_time {
            self.increment * delta_time
        } else {
            self.increment
        };
        self.accumulated_value += step;
        self.result = self.accumulated_value;
    }
}

/// Vector additive accumulator matching UE 6 FRigVMFunction_AccumulateVectorAdd.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateVectorAdd {
    pub increment: [f64; 3],
    pub initial_value: [f64; 3],
    pub integrate_delta_time: bool,
    pub result: [f64; 3],
    pub accumulated_value: [f64; 3],
    pub is_initialized: bool,
}

impl FRigVMFunctionAccumulateVectorAdd {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Add Increment (optionally scaled by DeltaTime) to AccumulatedValue.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.accumulated_value = self.initial_value;
            self.result = self.initial_value;
            self.is_initialized = true;
        }
        let step = if self.integrate_delta_time {
            math_lib::vec3_scale(self.increment, delta_time)
        } else {
            self.increment
        };
        self.accumulated_value = math_lib::vec3_add(self.accumulated_value, step);
        self.result = self.accumulated_value;
    }
}

/// Float multiplicative accumulator matching UE 6 FRigVMFunction_AccumulateFloatMul.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateFloatMul {
    pub multiplier: f32,
    pub initial_value: f32,
    pub integrate_delta_time: bool,
    pub result: f32,
    pub accumulated_value: f32,
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionAccumulateFloatMul {
    /// Construct with UE 6 defaults (Multiplier=1, InitialValue=1).
    fn default() -> Self {
        Self {
            multiplier: 1.0,
            initial_value: 1.0,
            integrate_delta_time: false,
            result: 1.0,
            accumulated_value: 1.0,
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionAccumulateFloatMul {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Multiply AccumulatedValue by Multiplier (lerped from 1 when integrating delta time).
    pub fn execute(&mut self, delta_time: f32) {
        if !self.is_initialized {
            self.accumulated_value = self.initial_value;
            self.result = self.initial_value;
            self.is_initialized = true;
        }
        let factor = if self.integrate_delta_time {
            1.0 + (self.multiplier - 1.0) * delta_time
        } else {
            self.multiplier
        };
        self.accumulated_value *= factor;
        self.result = self.accumulated_value;
    }
}

/// Vector multiplicative accumulator matching UE 6 FRigVMFunction_AccumulateVectorMul.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateVectorMul {
    pub multiplier: [f64; 3],
    pub initial_value: [f64; 3],
    pub integrate_delta_time: bool,
    pub result: [f64; 3],
    pub accumulated_value: [f64; 3],
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionAccumulateVectorMul {
    /// Construct with UE 6 defaults (unit vectors).
    fn default() -> Self {
        Self {
            multiplier: [1.0; 3],
            initial_value: [1.0; 3],
            integrate_delta_time: false,
            result: [1.0; 3],
            accumulated_value: [1.0; 3],
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionAccumulateVectorMul {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Multiply AccumulatedValue component-wise by Multiplier.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.accumulated_value = self.initial_value;
            self.result = self.initial_value;
            self.is_initialized = true;
        }
        let factor = if self.integrate_delta_time {
            math_lib::vec3_lerp([1.0; 3], self.multiplier, delta_time)
        } else {
            self.multiplier
        };
        self.accumulated_value = math_lib::vec3_mul(self.accumulated_value, factor);
        self.result = self.accumulated_value;
    }
}

/// Quaternion multiplicative accumulator matching UE 6 FRigVMFunction_AccumulateQuatMul.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateQuatMul {
    pub multiplier: FQuat,
    pub initial_value: FQuat,
    pub flip_order: bool,
    pub integrate_delta_time: bool,
    pub result: FQuat,
    pub accumulated_value: FQuat,
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionAccumulateQuatMul {
    /// Construct with identity quaternions matching UE 6.
    fn default() -> Self {
        let id = FQuat([0.0, 0.0, 0.0, 1.0]);
        Self {
            multiplier: id,
            initial_value: id,
            flip_order: false,
            integrate_delta_time: false,
            result: id,
            accumulated_value: id,
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionAccumulateQuatMul {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Compose quaternion Multiplier into AccumulatedValue with optional FlipOrder.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.accumulated_value = self.initial_value;
            self.result = self.initial_value;
            self.is_initialized = true;
        }
        let factor = if self.integrate_delta_time {
            math_lib::quat_slerp(FQuat([0.0, 0.0, 0.0, 1.0]), self.multiplier, delta_time)
        } else {
            self.multiplier
        };
        self.accumulated_value = if self.flip_order {
            math_lib::quat_mul(factor, self.accumulated_value)
        } else {
            math_lib::quat_mul(self.accumulated_value, factor)
        };
        self.result = self.accumulated_value;
    }
}

/// Transform multiplicative accumulator matching UE 6 FRigVMFunction_AccumulateTransformMul.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateTransformMul {
    pub multiplier: FTransform,
    pub initial_value: FTransform,
    pub flip_order: bool,
    pub integrate_delta_time: bool,
    pub result: FTransform,
    pub accumulated_value: FTransform,
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionAccumulateTransformMul {
    /// Construct with identity transforms matching UE 6.
    fn default() -> Self {
        let id = FTransform::identity();
        Self {
            multiplier: id,
            initial_value: id,
            flip_order: false,
            integrate_delta_time: false,
            result: id,
            accumulated_value: id,
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionAccumulateTransformMul {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Compose transform Multiplier into AccumulatedValue matching UE 6.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.accumulated_value = self.initial_value;
            self.result = self.initial_value;
            self.is_initialized = true;
        }
        let factor = if self.integrate_delta_time {
            FTransform {
                translation: math_lib::vec3_lerp([1.0; 3], self.multiplier.translation, delta_time),
                rotation: math_lib::quat_slerp(
                    FQuat([0.0, 0.0, 0.0, 1.0]),
                    self.multiplier.rotation,
                    delta_time,
                ),
                scale: math_lib::vec3_lerp([1.0; 3], self.multiplier.scale, delta_time),
            }
        } else {
            self.multiplier
        };
        self.accumulated_value = if self.flip_order {
            math_lib::transform_multiply(&factor, &self.accumulated_value)
        } else {
            math_lib::transform_multiply(&self.accumulated_value, &factor)
        };
        self.result = self.accumulated_value;
    }
}

/// Float lerp accumulator matching UE 6 FRigVMFunction_AccumulateFloatLerp.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateFloatLerp {
    pub target_value: f32,
    pub initial_value: f32,
    pub blend: f32,
    pub integrate_delta_time: bool,
    pub result: f32,
    pub accumulated_value: f32,
    pub is_initialized: bool,
}

impl FRigVMFunctionAccumulateFloatLerp {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Blend AccumulatedValue toward TargetValue by clamped Blend.
    pub fn execute(&mut self, delta_time: f32) {
        if !self.is_initialized {
            self.accumulated_value = self.initial_value;
            self.result = self.initial_value;
            self.is_initialized = true;
        }
        let b = if self.integrate_delta_time {
            (delta_time * self.blend).clamp(0.0, 1.0)
        } else {
            self.blend.clamp(0.0, 1.0)
        };
        self.accumulated_value += (self.target_value - self.accumulated_value) * b;
        self.result = self.accumulated_value;
    }
}

/// Vector lerp accumulator matching UE 6 FRigVMFunction_AccumulateVectorLerp.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateVectorLerp {
    pub target_value: [f64; 3],
    pub initial_value: [f64; 3],
    pub blend: f32,
    pub integrate_delta_time: bool,
    pub result: [f64; 3],
    pub accumulated_value: [f64; 3],
    pub is_initialized: bool,
}

impl FRigVMFunctionAccumulateVectorLerp {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Blend AccumulatedValue toward TargetValue by clamped Blend.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.accumulated_value = self.initial_value;
            self.result = self.initial_value;
            self.is_initialized = true;
        }
        let b = if self.integrate_delta_time {
            (delta_time * f64::from(self.blend)).clamp(0.0, 1.0)
        } else {
            f64::from(self.blend).clamp(0.0, 1.0)
        };
        self.accumulated_value = math_lib::vec3_lerp(self.accumulated_value, self.target_value, b);
        self.result = self.accumulated_value;
    }
}

/// Quaternion slerp accumulator matching UE 6 FRigVMFunction_AccumulateQuatLerp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateQuatLerp {
    pub target_value: FQuat,
    pub initial_value: FQuat,
    pub blend: f32,
    pub integrate_delta_time: bool,
    pub result: FQuat,
    pub accumulated_value: FQuat,
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionAccumulateQuatLerp {
    /// Construct with identity quaternions matching UE 6.
    fn default() -> Self {
        let id = FQuat([0.0, 0.0, 0.0, 1.0]);
        Self {
            target_value: id,
            initial_value: id,
            blend: 0.0,
            integrate_delta_time: false,
            result: id,
            accumulated_value: id,
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionAccumulateQuatLerp {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Slerp AccumulatedValue toward TargetValue by clamped Blend.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.accumulated_value = self.initial_value;
            self.result = self.initial_value;
            self.is_initialized = true;
        }
        let b = if self.integrate_delta_time {
            (delta_time * f64::from(self.blend)).clamp(0.0, 1.0)
        } else {
            f64::from(self.blend).clamp(0.0, 1.0)
        };
        self.accumulated_value = math_lib::quat_slerp(self.accumulated_value, self.target_value, b);
        self.result = self.accumulated_value;
    }
}

/// Transform lerp accumulator matching UE 6 FRigVMFunction_AccumulateTransformLerp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateTransformLerp {
    pub target_value: FTransform,
    pub initial_value: FTransform,
    pub blend: f32,
    pub integrate_delta_time: bool,
    pub result: FTransform,
    pub accumulated_value: FTransform,
    pub is_initialized: bool,
}

impl Default for FRigVMFunctionAccumulateTransformLerp {
    /// Construct with identity transforms matching UE 6.
    fn default() -> Self {
        let id = FTransform::identity();
        Self {
            target_value: id,
            initial_value: id,
            blend: 0.0,
            integrate_delta_time: false,
            result: id,
            accumulated_value: id,
            is_initialized: false,
        }
    }
}

impl FRigVMFunctionAccumulateTransformLerp {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Interpolate AccumulatedValue toward TargetValue by clamped Blend.
    pub fn execute(&mut self, delta_time: f64) {
        if !self.is_initialized {
            self.accumulated_value = self.initial_value;
            self.result = self.initial_value;
            self.is_initialized = true;
        }
        let b = if self.integrate_delta_time {
            (delta_time * f64::from(self.blend)).clamp(0.0, 1.0)
        } else {
            f64::from(self.blend).clamp(0.0, 1.0)
        };
        self.accumulated_value = math_lib::FRigVMMathLibrary::lerp_transform(
            &self.accumulated_value,
            &self.target_value,
            b as f32,
        );
        self.result = self.accumulated_value;
    }
}

/// Running float min/max accumulator matching UE 6 FRigVMFunction_AccumulateFloatRange.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateFloatRange {
    pub value: f32,
    pub minimum: f32,
    pub maximum: f32,
    pub accumulated_minimum: f32,
    pub accumulated_maximum: f32,
    pub is_initialized: bool,
}

impl FRigVMFunctionAccumulateFloatRange {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Expand running Minimum and Maximum bounds with Value.
    pub fn execute(&mut self) {
        if !self.is_initialized {
            self.minimum = self.value;
            self.maximum = self.value;
            self.accumulated_minimum = self.value;
            self.accumulated_maximum = self.value;
            self.is_initialized = true;
        }
        self.accumulated_minimum = self.accumulated_minimum.min(self.value);
        self.accumulated_maximum = self.accumulated_maximum.max(self.value);
        self.minimum = self.accumulated_minimum;
        self.maximum = self.accumulated_maximum;
    }
}

/// Running vector component-wise min/max accumulator matching UE 6 FRigVMFunction_AccumulateVectorRange.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionAccumulateVectorRange {
    pub value: [f64; 3],
    pub minimum: [f64; 3],
    pub maximum: [f64; 3],
    pub accumulated_minimum: [f64; 3],
    pub accumulated_maximum: [f64; 3],
    pub is_initialized: bool,
}

impl FRigVMFunctionAccumulateVectorRange {
    /// Reset initialization state matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.is_initialized = false;
    }

    /// Expand running component-wise Minimum and Maximum bounds with Value.
    pub fn execute(&mut self) {
        if !self.is_initialized {
            self.minimum = self.value;
            self.maximum = self.value;
            self.accumulated_minimum = self.value;
            self.accumulated_maximum = self.value;
            self.is_initialized = true;
        }
        for i in 0..3 {
            self.accumulated_minimum[i] = self.accumulated_minimum[i].min(self.value[i]);
            self.accumulated_maximum[i] = self.accumulated_maximum[i].max(self.value[i]);
        }
        self.minimum = self.accumulated_minimum;
        self.maximum = self.accumulated_maximum;
    }
}
