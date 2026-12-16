use crate::movie_scene_channel_override_container::UMovieSceneChannelOverrideContainer;
use std::collections::HashMap;

/// Per-section map of overridden channel containers matching UE 6 UMovieSceneSectionChannelOverrideRegistry.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneSectionChannelOverrideRegistry {
    pub overrides: HashMap<String, UMovieSceneChannelOverrideContainer>,
}

impl UMovieSceneSectionChannelOverrideRegistry {
    /// Register or replace an override container for `channel_name`.
    pub fn add_channel(
        &mut self,
        channel_name: impl Into<String>,
        container: UMovieSceneChannelOverrideContainer,
    ) {
        self.overrides.insert(channel_name.into(), container);
    }

    /// Remove an override container by `channel_name`.
    pub fn remove_channel(&mut self, channel_name: &str) -> bool {
        self.overrides.remove(channel_name).is_some()
    }

    /// Retrieve an override container by `channel_name`.
    pub fn get_channel(&self, channel_name: &str) -> Option<&UMovieSceneChannelOverrideContainer> {
        self.overrides.get(channel_name)
    }

    /// Return count of active channel overrides.
    pub fn num_channels(&self) -> usize {
        self.overrides.len()
    }
}
