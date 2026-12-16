use crate::env_query_types::{FEnvQueryItem, FEnvRotator};
use ue_core::transform::FVector;

/// Direction/rotation EQS item type matching UE 6 UEnvQueryItemType_Direction.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UEnvQueryItemType_Direction;

impl UEnvQueryItemType_Direction {
    /// Construct a direction item storing normalized forward vector and rotator.
    pub fn make_item(direction: FVector, rotation: FEnvRotator) -> FEnvQueryItem {
        FEnvQueryItem {
            score: 0.0,
            location: direction,
            rotation,
            actor_id: 0,
            is_discarded: false,
        }
    }
}
