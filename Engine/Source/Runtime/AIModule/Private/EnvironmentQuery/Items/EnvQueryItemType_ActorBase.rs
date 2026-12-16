use crate::env_query_types::FEnvQueryItem;
use ue_core::transform::FVector;

/// Base actor-backed EQS item type matching UE 6 UEnvQueryItemType_ActorBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UEnvQueryItemType_ActorBase;

impl UEnvQueryItemType_ActorBase {
    /// Return actor ID and cached world location from `item`.
    pub fn get_actor_and_location(item: &FEnvQueryItem) -> Option<(u64, FVector)> {
        (item.actor_id != 0).then_some((item.actor_id, item.location))
    }
}
