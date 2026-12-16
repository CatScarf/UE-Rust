use crate::i_movie_scene_playback_capability::IMovieScenePlaybackCapability;

/// Event trigger suppression capability matching UE 6 FEventTriggerControlPlaybackCapability.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FEventTriggerControlPlaybackCapability {
    pub is_disabling_event_triggers: bool,
    pub disable_until_time: Option<f64>,
}

impl IMovieScenePlaybackCapability for FEventTriggerControlPlaybackCapability {
    /// Return capability identifier.
    fn capability_name(&self) -> &'static str {
        "EventTriggerControlPlaybackCapability"
    }

    /// Re-enable event triggers.
    fn reset_capability(&mut self) {
        self.is_disabling_event_triggers = false;
        self.disable_until_time = None;
    }
}
