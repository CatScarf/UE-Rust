use std::collections::HashMap;

/// Per-property initial value cache matching UE 6 FInitialValueCache.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FInitialValueCache {
    pub values: HashMap<(u64, u32), f64>,
}

impl FInitialValueCache {
    /// Cache initial value for `(object_id, property_hash)` if absent and return its index value.
    pub fn cache_initial_value(&mut self, object_id: u64, property_hash: u32, value: f64) -> f64 {
        *self
            .values
            .entry((object_id, property_hash))
            .or_insert(value)
    }

    /// Reset all cached initial values.
    pub fn reset(&mut self) {
        self.values.clear();
    }
}
