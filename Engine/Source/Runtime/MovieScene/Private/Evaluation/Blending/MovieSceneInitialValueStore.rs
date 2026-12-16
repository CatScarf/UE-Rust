use std::collections::HashMap;

/// Initial pre-animation property value cache for relative/additive blending matching UE 6 FMovieSceneInitialValueStore.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneInitialValueStore {
    pub values: HashMap<(u64, u32), f64>,
}

impl FMovieSceneInitialValueStore {
    /// Cache initial value for `(object_id, property_id)` if not already recorded.
    pub fn get_or_insert(&mut self, object_id: u64, property_id: u32, initial: f64) -> f64 {
        *self
            .values
            .entry((object_id, property_id))
            .or_insert(initial)
    }

    /// Clear all cached initial values.
    pub fn reset(&mut self) {
        self.values.clear();
    }
}
