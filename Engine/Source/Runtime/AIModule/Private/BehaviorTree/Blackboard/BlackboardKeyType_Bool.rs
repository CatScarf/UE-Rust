use crate::blackboard_key_type::{EBlackboardKeyOperation, FBlackboardValue, UBlackboardKeyType};

/// Boolean blackboard key type matching UE 6 UBlackboardKeyType_Bool.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UBlackboardKeyType_Bool {
    pub base: UBlackboardKeyType,
    pub default_value: bool,
}

impl Default for UBlackboardKeyType_Bool {
    /// Initialize bool key type with 1-byte value size and basic ops.
    fn default() -> Self {
        Self {
            base: UBlackboardKeyType {
                value_size: 1,
                supported_op: EBlackboardKeyOperation::Basic,
                is_instanced: false,
            },
            default_value: false,
        }
    }
}

impl UBlackboardKeyType_Bool {
    /// Extract boolean from `val`, defaulting to `false`.
    pub fn get_value(val: &FBlackboardValue) -> bool {
        match val {
            FBlackboardValue::Bool(b) => *b,
            _ => false,
        }
    }
}
