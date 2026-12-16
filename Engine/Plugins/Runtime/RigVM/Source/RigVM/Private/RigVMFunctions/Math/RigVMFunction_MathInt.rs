use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};

/// Integer constant wrapper matching UE 6 FRigVMFunction_MathIntMake.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathIntMake {
    pub value: i32,
}

/// Binary integer math operations matching UE 6 FRigVMFunction_MathInt*.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMFunctionMathIntBinary {
    pub a: i32,
    pub b: i32,
    pub result: i32,
}

impl FRigVMFunctionMathIntBinary {
    /// Compute A + B.
    pub fn add(&mut self) {
        self.result = self.a.wrapping_add(self.b);
    }

    /// Compute A - B.
    pub fn sub(&mut self) {
        self.result = self.a.wrapping_sub(self.b);
    }

    /// Compute A * B.
    pub fn mul(&mut self) {
        self.result = self.a.wrapping_mul(self.b);
    }

    /// Compute A / B, warning and returning 0 when B == 0.
    pub fn div(&mut self, log: Option<&mut FRigVMLog>) {
        if self.b == 0 {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathIntDiv",
                    0,
                    "B is 0",
                );
            }
            self.result = 0;
            return;
        }
        self.result = self.a.wrapping_div(self.b);
    }

    /// Compute A % B, warning and returning 0 when B <= 0.
    pub fn modulo(&mut self, log: Option<&mut FRigVMLog>) {
        if self.b <= 0 {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathIntMod",
                    0,
                    "B needs to be greater than 0",
                );
            }
            self.result = 0;
            return;
        }
        self.result = self.a % self.b;
    }

    /// Compute min(A, B).
    pub fn min(&mut self) {
        self.result = self.a.min(self.b);
    }

    /// Compute max(A, B).
    pub fn max(&mut self) {
        self.result = self.a.max(self.b);
    }

    /// Compute integer exponentiation A^B matching UE 6 FRigVMFunction_MathIntPow_Execute.
    pub fn pow(&mut self) {
        if self.b >= 0 {
            let mut result = 1i32;
            let mut p = self.a;
            let mut n = self.b as u32;
            loop {
                if (n & 1) != 0 {
                    result = p.wrapping_mul(result);
                }
                n >>= 1;
                if n == 0 {
                    break;
                }
                p = p.wrapping_mul(p);
            }
            self.result = result;
        } else if self.a.abs() > 1 {
            self.result = 0;
        } else {
            self.result = if self.a == 0 { i32::MAX } else { 1 };
        }
    }
}

/// Unary integer math helper matching UE 6 Negate/Abs/Sign/Conversions.
pub struct FRigVMFunctionMathIntOps;

impl FRigVMFunctionMathIntOps {
    /// Negate an integer.
    pub fn negate(value: i32) -> i32 {
        value.wrapping_neg()
    }

    /// Compute absolute value of an integer.
    pub fn abs(value: i32) -> i32 {
        value.wrapping_abs()
    }

    /// Convert i32 to f32.
    pub fn to_float(value: i32) -> f32 {
        value as f32
    }

    /// Convert i32 to f64.
    pub fn to_double(value: i32) -> f64 {
        f64::from(value)
    }

    /// Return -1 for negative values and +1 for zero or positive values matching UE 6.
    pub fn sign(value: i32) -> i32 {
        if value < 0 { -1 } else { 1 }
    }

    /// Clamp Value to [Minimum, Maximum].
    pub fn clamp(value: i32, minimum: i32, maximum: i32) -> i32 {
        value.clamp(minimum, maximum)
    }

    /// Return A == B.
    pub fn equals(a: i32, b: i32) -> bool {
        a == b
    }

    /// Return A != B.
    pub fn not_equals(a: i32, b: i32) -> bool {
        a != b
    }

    /// Return A > B.
    pub fn greater(a: i32, b: i32) -> bool {
        a > b
    }

    /// Return A < B.
    pub fn less(a: i32, b: i32) -> bool {
        a < b
    }

    /// Return A >= B.
    pub fn greater_equal(a: i32, b: i32) -> bool {
        a >= b
    }

    /// Return A <= B.
    pub fn less_equal(a: i32, b: i32) -> bool {
        a <= b
    }

    /// Sum all elements of an integer slice.
    pub fn array_sum(array: &[i32]) -> i32 {
        array.iter().copied().fold(0i32, i32::wrapping_add)
    }

    /// Compute integer average of an integer slice, warning when empty.
    pub fn array_average(array: &[i32], log: Option<&mut FRigVMLog>) -> i32 {
        if array.is_empty() {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathIntArrayAverage",
                    0,
                    "Array is empty",
                );
            }
            return 0;
        }
        Self::array_sum(array) / array.len() as i32
    }

    /// Format Number zero-padded up to min(8, PaddedSize) for non-negative integers.
    pub fn to_string(number: i32, padded_size: i32) -> String {
        let mut result = number.to_string();
        if number >= 0 {
            let target = padded_size.clamp(0, 8) as usize;
            while result.len() < target {
                result.insert(0, '0');
            }
        }
        result
    }

    /// Format Number as a padded FName matching UE 6 FRigVMFunction_MathIntToName.
    pub fn to_name(number: i32, padded_size: i32) -> String {
        Self::to_string(number, padded_size)
    }
}
