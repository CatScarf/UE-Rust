use crate::blackboard_key_type::{
    EBlackboardKeyOperation, ETextKeyOperation, FBlackboardValue, UBlackboardKeyType,
};

/// String blackboard key type matching UE 6 UBlackboardKeyType_String.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UBlackboardKeyType_String {
    pub base: UBlackboardKeyType,
    pub default_value: String,
}

impl Default for UBlackboardKeyType_String {
    /// Initialize string key type supporting text comparisons.
    fn default() -> Self {
        Self {
            base: UBlackboardKeyType {
                value_size: 16,
                supported_op: EBlackboardKeyOperation::Text,
                is_instanced: true,
            },
            default_value: String::new(),
        }
    }
}

impl UBlackboardKeyType_String {
    /// Evaluate text comparison against a stored string value.
    pub fn test_text(val: &FBlackboardValue, op: ETextKeyOperation, rhs: &str) -> bool {
        let lhs = match val {
            FBlackboardValue::String(s) => s.as_str(),
            _ => "",
        };
        match op {
            ETextKeyOperation::Equal => lhs == rhs,
            ETextKeyOperation::NotEqual => lhs != rhs,
            ETextKeyOperation::Contain => lhs.contains(rhs),
            ETextKeyOperation::NotContain => !lhs.contains(rhs),
        }
    }
}
