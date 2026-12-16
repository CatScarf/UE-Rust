use std::collections::HashMap;

/// Cached bound object resolution map matching UE 6 FMovieSceneEvaluationState.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEvaluationState {
    pub object_cache: HashMap<(u32, u128), Vec<u64>>,
    pub version: u32,
}

impl FMovieSceneEvaluationState {
    /// Cache bound actor/object IDs for `(sequence_id, binding_guid)`.
    pub fn cache_objects(&mut self, sequence_id: u32, binding_guid: u128, objects: Vec<u64>) {
        self.object_cache
            .insert((sequence_id, binding_guid), objects);
    }

    /// Retrieve cached bound objects for `(sequence_id, binding_guid)`.
    pub fn find_bound_objects(&self, sequence_id: u32, binding_guid: u128) -> &[u64] {
        self.object_cache
            .get(&(sequence_id, binding_guid))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Invalidate all cached binding lookups.
    pub fn invalidate_all(&mut self) {
        self.object_cache.clear();
        self.version = self.version.wrapping_add(1);
    }
}
