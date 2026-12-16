use crate::env_query_types::FEnvQueryItem;

/// Base EQS item type descriptor matching UE 6 UEnvQueryItemType.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UEnvQueryItemType {
    pub value_size: usize,
}

impl UEnvQueryItemType {
    /// Return a short human-readable description of `item`.
    pub fn get_description(item: &FEnvQueryItem) -> String {
        format!(
            "Item(loc=({:.1},{:.1},{:.1}), score={:.3})",
            item.location[0], item.location[1], item.location[2], item.score
        )
    }
}
