use crate::i_movie_scene_playback_capability::IMovieScenePlaybackCapability;

/// Event receiver contexts capability matching UE 6 FEventContextsPlaybackCapability.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FEventContextsPlaybackCapability {
    pub receiver_object_ids: Vec<u64>,
}

impl IMovieScenePlaybackCapability for FEventContextsPlaybackCapability {
    /// Return capability identifier.
    fn capability_name(&self) -> &'static str {
        "EventContextsPlaybackCapability"
    }

    /// Clear registered event receiver contexts.
    fn reset_capability(&mut self) {
        self.receiver_object_ids.clear();
    }
}
