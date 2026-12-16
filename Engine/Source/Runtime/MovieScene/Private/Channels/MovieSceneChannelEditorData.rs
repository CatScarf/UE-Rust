/// Editor display metadata for a Sequencer channel matching UE 6 FMovieSceneChannelMetaData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneChannelMetaData {
    pub name: String,
    pub display_text: String,
    pub group: String,
    pub sort_order: u32,
    pub enabled: bool,
    pub can_collapse_to_track: bool,
    pub color: Option<[u8; 4]>,
}

impl FMovieSceneChannelMetaData {
    /// Create enabled metadata with a name and display label.
    pub fn new(name: impl Into<String>, display_text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            display_text: display_text.into(),
            group: String::new(),
            sort_order: 0,
            enabled: true,
            can_collapse_to_track: true,
            color: None,
        }
    }
}
