use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use std::f64::consts::{E, FRAC_PI_2, PI, TAU};

/// Small double tolerance matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f64 = 1.0e-8;

/// Double-precision math constants matching UE 6 MathDoubleConst* nodes.
pub struct FRigVMFunctionMathDoubleConstants;

impl FRigVMFunctionMathDoubleConstants {
    pub const PI: f64 = PI;
    pub const HALF_PI: f64 = FRAC_PI_2;
    pub const TWO_PI: f64 = TAU;
    pub const E: f64 = E;
}

/// Double-precision triangle angles produced by Law of Cosines.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionMathDoubleLawOfCosineResult {
    pub alpha_angle: f64,
    pub beta_angle: f64,
    pub gamma_angle: f64,
    pub valid: bool,
}

/// Complete double-precision math node suite matching UE 6 RigVMFunction_MathDouble.
pub struct FRigVMFunctionMathDoubleOps;

impl FRigVMFunctionMathDoubleOps {
    /// Compute A + B.
    pub fn add(a: f64, b: f64) -> f64 {
        a + b
    }

    /// Compute A - B.
    pub fn sub(a: f64, b: f64) -> f64 {
        a - b
    }

    /// Compute A * B.
    pub fn mul(a: f64, b: f64) -> f64 {
        a * b
    }

    /// Compute A / B, warning and returning 0 when |B| <= SMALL_NUMBER.
    pub fn div(a: f64, b: f64, log: Option<&mut FRigVMLog>) -> f64 {
        if b.abs() <= SMALL_NUMBER {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathDoubleDiv",
                    0,
                    "B is nearly 0.0",
                );
            }
            return 0.0;
        }
        a / b
    }

    /// Compute fmod(A, B), warning and returning 0 when B <= SMALL_NUMBER.
    pub fn modulo(a: f64, b: f64, log: Option<&mut FRigVMLog>) -> f64 {
        if b.abs() <= SMALL_NUMBER || b < 0.0 {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathDoubleMod",
                    0,
                    "B needs to be greater than 0",
                );
            }
            return 0.0;
        }
        a % b
    }

    /// Return min(A, B).
    pub fn min(a: f64, b: f64) -> f64 {
        a.min(b)
    }

    /// Return max(A, B).
    pub fn max(a: f64, b: f64) -> f64 {
        a.max(b)
    }

    /// Compute A^B.
    pub fn pow(a: f64, b: f64) -> f64 {
        a.powf(b)
    }

    /// Compute sqrt(Value), warning and returning 0 when Value < 0.
    pub fn sqrt(value: f64, log: Option<&mut FRigVMLog>) -> f64 {
        if value < 0.0 {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathDoubleSqrt",
                    0,
                    "Value is below zero",
                );
            }
            return 0.0;
        }
        value.sqrt()
    }

    /// Return -Value.
    pub fn negate(value: f64) -> f64 {
        -value
    }

    /// Return |Value|.
    pub fn abs(value: f64) -> f64 {
        value.abs()
    }

    /// Return 1.0 - Value.
    pub fn one_minus(value: f64) -> f64 {
        1.0 - value
    }

    /// Return (floor(Value), floor(Value) as i32).
    pub fn floor(value: f64) -> (f64, i32) {
        let r = value.floor();
        (r, r as i32)
    }

    /// Return (ceil(Value), ceil(Value) as i32).
    pub fn ceil(value: f64) -> (f64, i32) {
        let r = value.ceil();
        (r, r as i32)
    }

    /// Return (round(Value), round(Value) as i32).
    pub fn round(value: f64) -> (f64, i32) {
        let r = value.round();
        (r, r as i32)
    }

    /// Convert double to floored i32.
    pub fn to_int(value: f64) -> i32 {
        value.floor() as i32
    }

    /// Narrow double to f32.
    pub fn to_float(value: f64) -> f32 {
        value as f32
    }

    /// Return -1.0 for negative values and +1.0 for zero or positive values.
    pub fn sign(value: f64) -> f64 {
        if value < 0.0 { -1.0 } else { 1.0 }
    }

    /// Clamp Value to [Minimum, Maximum].
    pub fn clamp(value: f64, minimum: f64, maximum: f64) -> f64 {
        value.clamp(minimum, maximum)
    }

    /// Wrap Value into [Minimum, Maximum] matching UE 6 FMath::Wrap.
    pub fn wrap(value: f64, minimum: f64, maximum: f64) -> f64 {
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
    pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
        a + (b - a) * t
    }

    /// Remap Value from source range into target range.
    pub fn remap(
        value: f64,
        source_min: f64,
        source_max: f64,
        target_min: f64,
        target_max: f64,
        clamp: bool,
        log: Option<&mut FRigVMLog>,
    ) -> f64 {
        let mut ratio = 0.0f64;
        if (source_min - source_max).abs() <= 1.0e-4 {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathDoubleRemap",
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
    pub fn is_nearly_zero(value: f64, tolerance: f64, log: Option<&mut FRigVMLog>) -> bool {
        if tolerance < 0.0
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "MathDoubleIsNearlyZero",
                0,
                "Tolerance is below zero",
            );
        }
        value.abs() <= tolerance.max(SMALL_NUMBER)
    }

    /// Return whether |A - B| <= max(Tolerance, SMALL_NUMBER).
    pub fn is_nearly_equal(a: f64, b: f64, tolerance: f64, log: Option<&mut FRigVMLog>) -> bool {
        if tolerance < 0.0
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "MathDoubleIsNearlyEqual",
                0,
                "Tolerance is below zero",
            );
        }
        (a - b).abs() <= tolerance.max(SMALL_NUMBER)
    }

    /// Convert radians to degrees.
    pub fn deg(value: f64) -> f64 {
        value.to_degrees()
    }

    /// Convert degrees to radians.
    pub fn rad(value: f64) -> f64 {
        value.to_radians()
    }

    /// Compute sin(Value).
    pub fn sin(value: f64) -> f64 {
        value.sin()
    }

    /// Compute cos(Value).
    pub fn cos(value: f64) -> f64 {
        value.cos()
    }

    /// Compute tan(Value).
    pub fn tan(value: f64) -> f64 {
        value.tan()
    }

    /// Compute asin(Value) when in [-1, 1], else warn and return 0.
    pub fn asin(value: f64, log: Option<&mut FRigVMLog>) -> f64 {
        if !(-1.0..=1.0).contains(&value) {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathDoubleAsin",
                    0,
                    "Value is outside of valid range (-1 to 1)",
                );
            }
            return 0.0;
        }
        value.asin()
    }

    /// Compute acos(Value) when in [-1, 1], else warn and return 0.
    pub fn acos(value: f64, log: Option<&mut FRigVMLog>) -> f64 {
        if !(-1.0..=1.0).contains(&value) {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathDoubleAcos",
                    0,
                    "Value is outside of valid range (-1 to 1)",
                );
            }
            return 0.0;
        }
        value.acos()
    }

    /// Compute atan(Value).
    pub fn atan(value: f64) -> f64 {
        value.atan()
    }

    /// Compute atan2(A, B).
    pub fn atan2(a: f64, b: f64) -> f64 {
        a.atan2(b)
    }

    /// Solve triangle angles from side lengths (A, B, C) using the Law of Cosines.
    pub fn law_of_cosine(a: f64, b: f64, c: f64) -> FRigVMFunctionMathDoubleLawOfCosineResult {
        if a <= 0.0 || b <= 0.0 || c <= 0.0 || (a + b) < c || (a + c) < b || (b + c) < a {
            return FRigVMFunctionMathDoubleLawOfCosineResult::default();
        }
        let gamma = ((a * a + b * b - c * c) / (2.0 * a * b))
            .clamp(-1.0, 1.0)
            .acos();
        let beta = ((a * a + c * c - b * b) / (2.0 * a * c))
            .clamp(-1.0, 1.0)
            .acos();
        let alpha = PI - gamma - beta;
        FRigVMFunctionMathDoubleLawOfCosineResult {
            alpha_angle: alpha,
            beta_angle: beta,
            gamma_angle: gamma,
            valid: true,
        }
    }

    /// Compute exp(Value).
    pub fn exponential(value: f64) -> f64 {
        value.exp()
    }

    /// Sum all elements of a double slice.
    pub fn array_sum(array: &[f64]) -> f64 {
        array.iter().copied().sum()
    }

    /// Compute arithmetic mean of a double slice, warning when empty.
    pub fn array_average(array: &[f64], log: Option<&mut FRigVMLog>) -> f64 {
        if array.is_empty() {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathDoubleArrayAverage",
                    0,
                    "Array is empty",
                );
            }
            return 0.0;
        }
        Self::array_sum(array) / array.len() as f64
    }
}
