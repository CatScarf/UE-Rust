use crate::blackboard_key_type::{EBlackboardKeyOperation, FBlackboardValue, UBlackboardKeyType};

/// Class-reference blackboard key type matching UE 6 UBlackboardKeyType_Class.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UBlackboardKeyType_Class {
    pub base: UBlackboardKeyType,
    pub base_class_name: String,
    pub default_value: String,
}

impl Default for UBlackboardKeyType_Class {
    /// Initialize class key type with basic filter support.
    fn default() -> Self {
        Self {
            base: UBlackboardKeyType {
                value_size: 8,
                supported_op: EBlackboardKeyOperation::Basic,
                is_instanced: false,
            },
            base_class_name: "Object".to_string(),
            default_value: String::new(),
        }
    }
}

impl UBlackboardKeyType_Class {
    /// Extract stored class name if present.
    pub fn get_value(val: &FBlackboardValue) -> Option<&str> {
        match val {
            FBlackboardValue::Class(c) if !c.is_empty() => Some(c.as_str()),
            _ => None,
        }
    }
}
