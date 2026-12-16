use crate::blackboard_key_type::{EBlackboardKeyOperation, FBlackboardValue, UBlackboardKeyType};

/// Euler rotator blackboard key type matching UE 6 UBlackboardKeyType_Rotator.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBlackboardKeyType_Rotator {
    pub base: UBlackboardKeyType,
    pub default_value: [f64; 3],
    pub use_default_value: bool,
}

impl Default for UBlackboardKeyType_Rotator {
    /// Initialize rotator key type (24 bytes, basic set/unset check).
    fn default() -> Self {
        Self {
            base: UBlackboardKeyType {
                value_size: 24,
                supported_op: EBlackboardKeyOperation::Basic,
                is_instanced: false,
            },
            default_value: [0.0; 3],
            use_default_value: false,
        }
    }
}

impl UBlackboardKeyType_Rotator {
    /// Extract Euler rotator `[pitch, yaw, roll]` from `val` when set.
    pub fn get_rotation(val: &FBlackboardValue) -> Option<[f64; 3]> {
        match val {
            FBlackboardValue::Rotator(r) => Some(*r),
            _ => None,
        }
    }
}
