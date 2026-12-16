use crate::blackboard_key_type::{
    EArithmeticKeyOperation, EBlackboardKeyOperation, FBlackboardValue, UBlackboardKeyType,
};

/// Enum byte blackboard key type matching UE 6 UBlackboardKeyType_Enum.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UBlackboardKeyType_Enum {
    pub base: UBlackboardKeyType,
    pub enum_name: String,
    pub default_value: u8,
}

impl Default for UBlackboardKeyType_Enum {
    /// Initialize enum key type supporting arithmetic comparisons.
    fn default() -> Self {
        Self {
            base: UBlackboardKeyType {
                value_size: 1,
                supported_op: EBlackboardKeyOperation::Arithmetic,
                is_instanced: false,
            },
            enum_name: String::new(),
            default_value: 0,
        }
    }
}

impl UBlackboardKeyType_Enum {
    /// Test arithmetic comparison between stored enum byte and `rhs`.
    pub fn test_arithmetic(val: &FBlackboardValue, op: EArithmeticKeyOperation, rhs: u8) -> bool {
        let lhs = match val {
            FBlackboardValue::Enum(v) => *v,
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
