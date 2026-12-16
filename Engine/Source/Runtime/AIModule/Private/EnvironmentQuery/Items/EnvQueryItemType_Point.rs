use crate::env_query_types::FEnvQueryItem;
use ue_core::transform::FVector;

/// World-space 3D point EQS item type matching UE 6 UEnvQueryItemType_Point.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct UEnvQueryItemType_Point;

impl UEnvQueryItemType_Point {
    /// Wrap a world-space point into an FEnvQueryItem.
    pub fn make_item(location: FVector) -> FEnvQueryItem {
        FEnvQueryItem::from_location(location)
    }

    /// Extract the world-space point from an FEnvQueryItem.
    pub fn get_value(item: &FEnvQueryItem) -> FVector {
        item.location
    }
}
