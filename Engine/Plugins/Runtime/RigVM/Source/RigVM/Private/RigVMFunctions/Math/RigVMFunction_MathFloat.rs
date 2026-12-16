use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use std::f32::consts::{E, FRAC_PI_2, PI, TAU};

/// Small float tolerance matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f32 = 1.0e-8;

/// Float math constants matching UE 6 MathFloatConst* nodes.
pub struct FRigVMFunctionMathFloatConstants;

impl FRigVMFunctionMathFloatConstants {
    pub const PI: f32 = PI;
    pub const HALF_PI: f32 = FRAC_PI_2;
    pub const TWO_PI: f32 = TAU;
    pub const E: f32 = E;
}

/// Triangle angles produced by Law of Cosines matching UE 6 FRigVMFunction_MathFloatLawOfCosine.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionMathFloatLawOfCosineResult {
    pub alpha_angle: f32,
    pub beta_angle: f32,
    pub gamma_angle: f32,
    pub valid: bool,
}

/// Complete single-precision float math node suite matching UE 6 RigVMFunction_MathFloat.
pub struct FRigVMFunctionMathFloatOps;

impl FRigVMFunctionMathFloatOps {
    /// Compute A + B.
    pub fn add(a: f32, b: f32) -> f32 {
        a + b
    }

    /// Compute A - B.
    pub fn sub(a: f32, b: f32) -> f32 {
        a - b
    }

    /// Compute A * B.
    pub fn mul(a: f32, b: f32) -> f32 {
        a * b
    }

    /// Compute A / B, warning and returning 0 when |B| <= SMALL_NUMBER.
    pub fn div(a: f32, b: f32, log: Option<&mut FRigVMLog>) -> f32 {
        if b.abs() <= SMALL_NUMBER {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathFloatDiv",
                    0,
                    "B is nearly 0.f",
                );
            }
            return 0.0;
        }
        a / b
    }

    /// Compute fmod(A, B), warning and returning 0 when B <= SMALL_NUMBER.
    pub fn modulo(a: f32, b: f32, log: Option<&mut FRigVMLog>) -> f32 {
        if b.abs() <= SMALL_NUMBER || b < 0.0 {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathFloatMod",
                    0,
                    "B needs to be greater than 0",
                );
            }
            return 0.0;
        }
        a % b
    }

    /// Return min(A, B).
    pub fn min(a: f32, b: f32) -> f32 {
        a.min(b)
    }

    /// Return max(A, B).
    pub fn max(a: f32, b: f32) -> f32 {
        a.max(b)
    }

    /// Compute A^B.
    pub fn pow(a: f32, b: f32) -> f32 {
        a.powf(b)
    }

    /// Compute sqrt(Value), warning and returning 0 when Value < 0.
    pub fn sqrt(value: f32, log: Option<&mut FRigVMLog>) -> f32 {
        if value < 0.0 {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathFloatSqrt",
                    0,
                    "Value is below zero",
                );
            }
            return 0.0;
        }
        value.sqrt()
    }

    /// Return -Value.
    pub fn negate(value: f32) -> f32 {
        -value
    }

    /// Return |Value|.
    pub fn abs(value: f32) -> f32 {
        value.abs()
    }

    /// Return 1.0 - Value.
    pub fn one_minus(value: f32) -> f32 {
        1.0 - value
    }

    /// Return (floor(Value), floor(Value) as i32).
    pub fn floor(value: f32) -> (f32, i32) {
        let r = value.floor();
        (r, r as i32)
    }

    /// Return (ceil(Value), ceil(Value) as i32).
    pub fn ceil(value: f32) -> (f32, i32) {
        let r = value.ceil();
        (r, r as i32)
    }

    /// Return (round(Value), round(Value) as i32).
    pub fn round(value: f32) -> (f32, i32) {
        let r = value.round();
        (r, r as i32)
    }

    /// Convert float to floored i32 matching FMath::FloorToInt.
    pub fn to_int(value: f32) -> i32 {
        value.floor() as i32
    }

    /// Widen float to f64.
    pub fn to_double(value: f32) -> f64 {
        f64::from(value)
    }

    /// Return -1.0 for negative values and +1.0 for zero or positive values.
    pub fn sign(value: f32) -> f32 {
        if value < 0.0 { -1.0 } else { 1.0 }
    }

    /// Clamp Value to [Minimum, Maximum].
    pub fn clamp(value: f32, minimum: f32, maximum: f32) -> f32 {
        value.clamp(minimum, maximum)
    }

    /// Wrap Value into [Minimum, Maximum] matching UE 6 FMath::Wrap inclusive endpoint semantics.
    pub fn wrap(value: f32, minimum: f32, maximum: f32) -> f32 {
        let size = maximum - minimum;
        if size == 0.0 {
            return maximum;
        }
        let mut end_val = value;
        while end_val < minimum {
            end_val += size;
        }
        while end_val > maximum {
            end_val -= size;
        }
        end_val
    }

    /// Linearly interpolate between A and B by T.
    pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
        a + (b - a) * t
    }

    /// Remap Value from [SourceMinimum, SourceMaximum] into [TargetMinimum, TargetMaximum].
    pub fn remap(
        value: f32,
        source_min: f32,
        source_max: f32,
        target_min: f32,
        target_max: f32,
        clamp: bool,
        log: Option<&mut FRigVMLog>,
    ) -> f32 {
        let mut ratio = 0.0f32;
        if (source_min - source_max).abs() <= 1.0e-4 {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathFloatRemap",
                    0,
                    "The source minimum and maximum are the same.",
                );
            }
        } else {
            ratio = (value - source_min) / (source_max - source_min);
        }
        if clamp {
            ratio = ratio.clamp(0.0, 1.0);
        }
        Self::lerp(target_min, target_max, ratio)
    }

    /// Return whether |Value| <= max(Tolerance, SMALL_NUMBER).
    pub fn is_nearly_zero(value: f32, tolerance: f32, log: Option<&mut FRigVMLog>) -> bool {
        if tolerance < 0.0
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "MathFloatIsNearlyZero",
                0,
                "Tolerance is below zero",
            );
        }
        value.abs() <= tolerance.max(SMALL_NUMBER)
    }

    /// Return whether |A - B| <= max(Tolerance, SMALL_NUMBER).
    pub fn is_nearly_equal(a: f32, b: f32, tolerance: f32, log: Option<&mut FRigVMLog>) -> bool {
        if tolerance < 0.0
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "MathFloatIsNearlyEqual",
                0,
                "Tolerance is below zero",
            );
        }
        (a - b).abs() <= tolerance.max(SMALL_NUMBER)
    }

    /// Select IfTrue or IfFalse based on Condition.
    pub fn select_bool(condition: bool, if_true: f32, if_false: f32) -> f32 {
        if condition { if_true } else { if_false }
    }

    /// Convert radians to degrees.
    pub fn deg(value: f32) -> f32 {
        value.to_degrees()
    }

    /// Convert degrees to radians.
    pub fn rad(value: f32) -> f32 {
        value.to_radians()
    }

    /// Compute sin(Value).
    pub fn sin(value: f32) -> f32 {
        value.sin()
    }

    /// Compute cos(Value).
    pub fn cos(value: f32) -> f32 {
        value.cos()
    }

    /// Compute tan(Value).
    pub fn tan(value: f32) -> f32 {
        value.tan()
    }

    /// Compute asin(Value) when in [-1, 1], else warn and return 0.
    pub fn asin(value: f32, log: Option<&mut FRigVMLog>) -> f32 {
        if !(-1.0..=1.0).contains(&value) {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathFloatAsin",
                    0,
                    "Value is outside of valid range (-1 to 1)",
                );
            }
            return 0.0;
        }
        value.asin()
    }

    /// Compute acos(Value) when in [-1, 1], else warn and return 0.
    pub fn acos(value: f32, log: Option<&mut FRigVMLog>) -> f32 {
        if !(-1.0..=1.0).contains(&value) {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathFloatAcos",
                    0,
                    "Value is outside of valid range (-1 to 1)",
                );
            }
            return 0.0;
        }
        value.acos()
    }

    /// Compute atan(Value).
    pub fn atan(value: f32) -> f32 {
        value.atan()
    }

    /// Compute atan2(A, B).
    pub fn atan2(a: f32, b: f32) -> f32 {
        a.atan2(b)
    }

    /// Solve triangle interior angles from side lengths (A, B, C) using the Law of Cosines.
    pub fn law_of_cosine(a: f32, b: f32, c: f32) -> FRigVMFunctionMathFloatLawOfCosineResult {
        if a <= 0.0 || b <= 0.0 || c <= 0.0 || (a + b) < c || (a + c) < b || (b + c) < a {
            return FRigVMFunctionMathFloatLawOfCosineResult::default();
        }
        let gamma = ((a * a + b * b - c * c) / (2.0 * a * b))
            .clamp(-1.0, 1.0)
            .acos();
        let beta = ((a * a + c * c - b * b) / (2.0 * a * c))
            .clamp(-1.0, 1.0)
            .acos();
        let alpha = PI - gamma - beta;
        FRigVMFunctionMathFloatLawOfCosineResult {
            alpha_angle: alpha,
            beta_angle: beta,
            gamma_angle: gamma,
            valid: true,
        }
    }

    /// Compute exp(Value).
    pub fn exponential(value: f32) -> f32 {
        value.exp()
    }

    /// Sum all elements of a float slice.
    pub fn array_sum(array: &[f32]) -> f32 {
        array.iter().copied().sum()
    }

    /// Compute arithmetic mean of a float slice, warning when empty.
    pub fn array_average(array: &[f32], log: Option<&mut FRigVMLog>) -> f32 {
        if array.is_empty() {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathFloatArrayAverage",
                    0,
                    "Array is empty",
                );
            }
            return 0.0;
        }
        Self::array_sum(array) / array.len() as f32
    }
}
