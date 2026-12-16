use crate::blackboard_key_type::{
    EArithmeticKeyOperation, EBlackboardKeyOperation, FBlackboardValue, UBlackboardKeyType,
};

/// 32-bit integer blackboard key type matching UE 6 UBlackboardKeyType_Int.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UBlackboardKeyType_Int {
    pub base: UBlackboardKeyType,
    pub default_value: i32,
}

impl Default for UBlackboardKeyType_Int {
    /// Initialize integer key type supporting arithmetic comparisons.
    fn default() -> Self {
        Self {
            base: UBlackboardKeyType {
                value_size: 4,
                supported_op: EBlackboardKeyOperation::Arithmetic,
                is_instanced: false,
            },
            default_value: 0,
        }
    }
}

impl UBlackboardKeyType_Int {
    /// Test arithmetic comparison between stored integer and `rhs`.
    pub fn test_arithmetic(val: &FBlackboardValue, op: EArithmeticKeyOperation, rhs: i32) -> bool {
        let lhs = match val {
            FBlackboardValue::Int(v) => *v,
            _ => return false,
        };
        match op {
            EArithmeticKeyOperation::Equal => lhs == rhs,
            EArithmeticKeyOperation::NotEqual => lhs != rhs,
            EArithmeticKeyOperation::Less => lhs < rhs,
            EArithmeticKeyOperation::LessOrEqual => lhs <= rhs,
            EArithmeticKeyOperation::Greater => lhs > rhs,
            EArithmeticKeyOperation::GreaterOrEqual => lhs >= rhs,
        }
    }
}
