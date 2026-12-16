use crate::blackboard_key_type::{
    EArithmeticKeyOperation, EBlackboardKeyOperation, FBlackboardValue, UBlackboardKeyType,
};

/// Floating-point blackboard key type matching UE 6 UBlackboardKeyType_Float.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBlackboardKeyType_Float {
    pub base: UBlackboardKeyType,
    pub default_value: f32,
}

impl Default for UBlackboardKeyType_Float {
    /// Initialize float key type supporting arithmetic comparisons.
    fn default() -> Self {
        Self {
            base: UBlackboardKeyType {
                value_size: 4,
                supported_op: EBlackboardKeyOperation::Arithmetic,
                is_instanced: false,
            },
            default_value: 0.0,
        }
    }
}

impl UBlackboardKeyType_Float {
    /// Test arithmetic comparison between stored float and `rhs`.
    pub fn test_arithmetic(val: &FBlackboardValue, op: EArithmeticKeyOperation, rhs: f32) -> bool {
        let lhs = match val {
            FBlackboardValue::Float(v) => *v,
            _ => return false,
        };
        match op {
            EArithmeticKeyOperation::Equal => (lhs - rhs).abs() <= 1e-4,
            EArithmeticKeyOperation::NotEqual => (lhs - rhs).abs() > 1e-4,
            EArithmeticKeyOperation::Less => lhs < rhs,
            EArithmeticKeyOperation::LessOrEqual => lhs <= rhs,
            EArithmeticKeyOperation::Greater => lhs > rhs,
            EArithmeticKeyOperation::GreaterOrEqual => lhs >= rhs,
        }
    }
}
