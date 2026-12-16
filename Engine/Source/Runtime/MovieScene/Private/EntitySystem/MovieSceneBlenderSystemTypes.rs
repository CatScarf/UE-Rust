/// Unique blender system slot ID matching UE 6 FMovieSceneBlenderSystemID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FMovieSceneBlenderSystemID(pub u16);

/// Blend channel handle allocated by a blender system matching UE 6 FMovieSceneBlendChannelID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FMovieSceneBlendChannelID {
    pub system_id: FMovieSceneBlenderSystemID,
    pub channel_id: u16,
}

impl FMovieSceneBlendChannelID {
    /// Return true when this channel handle is assigned.
    pub fn is_valid(self) -> bool {
        self.channel_id != u16::MAX
    }
}
