use crate::i_movie_scene_playback_capability::IMovieScenePlaybackCapability;
use std::collections::HashMap;

/// Cached sequence director instance registry matching UE 6 FSequenceDirectorPlaybackCapability.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FSequenceDirectorPlaybackCapability {
    pub director_instances: HashMap<u32, u64>,
}

impl FSequenceDirectorPlaybackCapability {
    /// Register or retrieve a director instance ID for `sequence_id`.
    pub fn get_or_create_director(&mut self, sequence_id: u32, factory_id: u64) -> u64 {
        *self
            .director_instances
            .entry(sequence_id)
            .or_insert(factory_id)
    }
}

impl IMovieScenePlaybackCapability for FSequenceDirectorPlaybackCapability {
    /// Return capability identifier.
    fn capability_name(&self) -> &'static str {
        "SequenceDirectorPlaybackCapability"
    }

    /// Clear cached director instances.
    fn reset_capability(&mut self) {
        self.director_instances.clear();
    }
}
