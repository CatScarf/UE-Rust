/// Polymorphic channel override container matching UE 6 UMovieSceneChannelOverrideContainer.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneChannelOverrideContainer {
    pub channel_name: String,
    pub override_type_name: String,
    pub enabled: bool,
}

impl UMovieSceneChannelOverrideContainer {
    /// Construct an enabled channel override entry.
    pub fn new(channel_name: impl Into<String>, override_type_name: impl Into<String>) -> Self {
        Self {
            channel_name: channel_name.into(),
            override_type_name: override_type_name.into(),
            enabled: true,
        }
    }
}
