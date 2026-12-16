use crate::blackboard_key_type::{EBlackboardKeyOperation, UBlackboardKeyType};

/// Instanced struct blackboard key type matching UE 6 UBlackboardKeyType_Struct.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UBlackboardKeyType_Struct {
    pub base: UBlackboardKeyType,
    pub struct_type_name: String,
    pub default_bytes: Vec<u8>,
}

impl Default for UBlackboardKeyType_Struct {
    /// Initialize instanced struct key type.
    fn default() -> Self {
        Self {
            base: UBlackboardKeyType {
                value_size: 0,
                supported_op: EBlackboardKeyOperation::Basic,
                is_instanced: true,
            },
            struct_type_name: String::new(),
            default_bytes: Vec::new(),
        }
    }
}
