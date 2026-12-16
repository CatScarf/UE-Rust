use crate::movie_scene_pre_animated_capture_source::FPreAnimatedStateMetaData;
use std::collections::HashMap;

/// Active capture source tracker matching UE 6 FPreAnimatedCaptureSources.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FPreAnimatedCaptureSources {
    pub sources: HashMap<u64, Vec<FPreAnimatedStateMetaData>>,
}

impl FPreAnimatedCaptureSources {
    /// Register a capture metadata record under `source_key`.
    pub fn begin_tracking(&mut self, source_key: u64, meta: FPreAnimatedStateMetaData) {
        self.sources.entry(source_key).or_default().push(meta);
    }

    /// Stop tracking `source_key` and return its captured metadata entries.
    pub fn stop_tracking(&mut self, source_key: u64) -> Vec<FPreAnimatedStateMetaData> {
        self.sources.remove(&source_key).unwrap_or_default()
    }
}
