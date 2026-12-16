use crate::env_query_types::FEnvQueryItem;

/// Base UObject-backed EQS item type matching UE 6 UEnvQueryItemType_ObjectBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UEnvQueryItemType_ObjectBase;

impl UEnvQueryItemType_ObjectBase {
    /// Return the referenced object/actor identifier stored on `item`.
    pub fn get_object_id(item: &FEnvQueryItem) -> u64 {
        item.actor_id
    }
}
