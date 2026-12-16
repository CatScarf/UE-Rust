/// Dynamic playback capability marker interface matching UE 6 IPlaybackCapability.
pub trait IMovieScenePlaybackCapability {
    /// Return unique capability type name.
    fn capability_name(&self) -> &'static str;

    /// Reset transient runtime state when playback restarts.
    fn reset_capability(&mut self) {}
}
