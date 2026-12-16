use crate::blackboard_key_type::{EBlackboardKeyOperation, FBlackboardValue, UBlackboardKeyType};
use ue_core::transform::FVector;

/// 3D vector blackboard key type matching UE 6 UBlackboardKeyType_Vector.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBlackboardKeyType_Vector {
    pub base: UBlackboardKeyType,
    pub default_value: FVector,
    pub use_default_value: bool,
}

impl Default for UBlackboardKeyType_Vector {
    /// Initialize vector key type (24 bytes, basic set/unset check).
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

impl UBlackboardKeyType_Vector {
    /// Extract 3D location from `val` when set and finite.
    pub fn get_location(val: &FBlackboardValue) -> Option<FVector> {
        match val {
            FBlackboardValue::Vector(v)
                if v[0].is_finite() && v[1].is_finite() && v[2].is_finite() =>
            {
                Some(*v)
            }
            _ => None,
        }
    }
}
