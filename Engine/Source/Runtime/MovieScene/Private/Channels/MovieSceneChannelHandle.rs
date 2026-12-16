/// Stable reference to a channel within a channel proxy matching UE 6 FMovieSceneChannelHandle.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct FMovieSceneChannelHandle {
    pub channel_type_name: String,
    pub channel_index: usize,
    pub proxy_id: u64,
}

impl FMovieSceneChannelHandle {
    /// Construct a handle addressing `channel_type_name` at `channel_index`.
    pub fn new(proxy_id: u64, channel_type_name: impl Into<String>, channel_index: usize) -> Self {
        Self {
            channel_type_name: channel_type_name.into(),
            channel_index,
            proxy_id,
        }
    }

    /// Return true when this handle targets a named channel type.
    pub fn is_valid(&self) -> bool {
        !self.channel_type_name.is_empty()
    }
}
