use crate::blackboard_key_type::{EBlackboardKeyOperation, UBlackboardKeyType};

/// Native C++ enum blackboard key type matching UE 6 UBlackboardKeyType_NativeEnum.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UBlackboardKeyType_NativeEnum {
    pub base: UBlackboardKeyType,
    pub enum_name: String,
    pub default_value: u8,
}

impl Default for UBlackboardKeyType_NativeEnum {
    /// Initialize native enum key type.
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
