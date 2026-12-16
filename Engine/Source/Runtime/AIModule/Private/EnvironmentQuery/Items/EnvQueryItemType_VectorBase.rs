use crate::env_query_types::{FEnvQueryItem, FEnvRotator};
use ue_core::transform::FVector;

/// Base vector-valued EQS item type matching UE 6 UEnvQueryItemType_VectorBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UEnvQueryItemType_VectorBase;

impl UEnvQueryItemType_VectorBase {
    /// Read item world location.
    pub fn get_item_location(item: &FEnvQueryItem) -> FVector {
        item.location
    }

    /// Read item world rotation.
    pub fn get_item_rotation(item: &FEnvQueryItem) -> FEnvRotator {
        item.rotation
    }
}
