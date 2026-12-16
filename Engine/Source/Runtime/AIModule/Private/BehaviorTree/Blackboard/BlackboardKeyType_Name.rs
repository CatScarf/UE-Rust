use crate::blackboard_key_type::{
    EBlackboardKeyOperation, ETextKeyOperation, FBlackboardValue, UBlackboardKeyType,
};

/// FName blackboard key type matching UE 6 UBlackboardKeyType_Name.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UBlackboardKeyType_Name {
    pub base: UBlackboardKeyType,
    pub default_value: String,
}

impl Default for UBlackboardKeyType_Name {
    /// Initialize name key type supporting text comparisons.
    fn default() -> Self {
        Self {
            base: UBlackboardKeyType {
                value_size: 8,
                supported_op: EBlackboardKeyOperation::Text,
                is_instanced: false,
            },
            default_value: String::new(),
        }
    }
}

impl UBlackboardKeyType_Name {
    /// Evaluate text comparison against a stored Name value.
    pub fn test_text(val: &FBlackboardValue, op: ETextKeyOperation, rhs: &str) -> bool {
        let lhs = match val {
            FBlackboardValue::Name(s) => s.as_str(),
            _ => "",
        };
        match op {
            ETextKeyOperation::Equal => lhs.eq_ignore_ascii_case(rhs),
            ETextKeyOperation::NotEqual => !lhs.eq_ignore_ascii_case(rhs),
            ETextKeyOperation::Contain => lhs.contains(rhs),
            ETextKeyOperation::NotContain => !lhs.contains(rhs),
        }
    }
}
