use crate::env_query_types::{FEnvQueryItem, FEnvRotator};
use ue_core::transform::FVector;

/// Concrete actor EQS item type matching UE 6 UEnvQueryItemType_Actor.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UEnvQueryItemType_Actor;

impl UEnvQueryItemType_Actor {
    /// Construct an actor item matching UE 6 UEnvQueryItemType_Actor::SetValue.
    pub fn make_item(actor_id: u64, location: FVector, rotation: FEnvRotator) -> FEnvQueryItem {
        FEnvQueryItem::from_actor(actor_id, location, rotation)
    }
}
