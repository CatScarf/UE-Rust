use crate::env_query_types::{FEnvQueryItem, FEnvRotator};
use ue_core::transform::FVector;

/// Location-plus-rotation EQS item type matching UE 6 UEnvQueryItemType_OrientedPoint.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UEnvQueryItemType_OrientedPoint;

impl UEnvQueryItemType_OrientedPoint {
    /// Construct an oriented point item with location and rotation.
    pub fn make_item(location: FVector, rotation: FEnvRotator) -> FEnvQueryItem {
        FEnvQueryItem {
            score: 0.0,
            location,
            rotation,
            actor_id: 0,
            is_discarded: false,
        }
    }
}
