use crate::blackboard_key_type::{EBlackboardKeyOperation, FBlackboardValue, UBlackboardKeyType};

/// UObject/actor handle blackboard key type matching UE 6 UBlackboardKeyType_Object.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UBlackboardKeyType_Object {
    pub base: UBlackboardKeyType,
    pub base_class_name: String,
    pub default_value: u64,
}

impl Default for UBlackboardKeyType_Object {
    /// Initialize object handle key type.
    fn default() -> Self {
        Self {
            base: UBlackboardKeyType {
                value_size: 8,
                supported_op: EBlackboardKeyOperation::Basic,
                is_instanced: false,
            },
            base_class_name: "Object".to_string(),
            default_value: 0,
        }
    }
}

impl UBlackboardKeyType_Object {
    /// Extract non-zero object ID from `val`.
    pub fn get_value(val: &FBlackboardValue) -> Option<u64> {
        match val {
            FBlackboardValue::Object(id) if *id != 0 => Some(*id),
            _ => None,
        }
    }
}
