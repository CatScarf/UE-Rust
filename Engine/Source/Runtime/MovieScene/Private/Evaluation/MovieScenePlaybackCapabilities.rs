use std::collections::HashMap;

/// Type-indexed playback capability registry matching UE 6 FPlaybackCapabilities.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieScenePlaybackCapabilities {
    pub flags: HashMap<String, bool>,
}

impl FMovieScenePlaybackCapabilities {
    /// Enable or disable a named playback capability.
    pub fn set_capability(&mut self, name: impl Into<String>, enabled: bool) {
        self.flags.insert(name.into(), enabled);
    }

    /// Return true when capability `name` is registered and enabled.
    pub fn has_capability(&self, name: &str) -> bool {
        self.flags.get(name).copied().unwrap_or(false)
    }
}
