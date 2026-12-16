/// MovieScene timeline data change observer matching UE 6 UE::MovieScene::ISequenceDataEventHandler.
pub trait ISequenceDataEventHandler {
    /// Invoked when a track is added to the movie scene.
    fn on_track_added(&mut self, track_name: &str);

    /// Invoked when a track is removed from the movie scene.
    fn on_track_removed(&mut self, track_name: &str);
}
