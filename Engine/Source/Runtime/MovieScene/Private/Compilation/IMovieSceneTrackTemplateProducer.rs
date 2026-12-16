use crate::movie_scene_track::UMovieSceneTrack;

/// Legacy evaluation template producer interface matching UE 6 IMovieSceneTrackTemplateProducer.
pub trait IMovieSceneTrackTemplateProducer {
    /// Produce compiled segment count from `track`.
    fn compile_track_template(&self, track: &UMovieSceneTrack) -> usize;
}
