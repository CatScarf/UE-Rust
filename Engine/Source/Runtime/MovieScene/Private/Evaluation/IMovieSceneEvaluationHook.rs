use crate::movie_scene_channel::FFrameTime;

/// Section evaluation hook lifecycle callback matching UE 6 IMovieSceneEvaluationHook.
pub trait IMovieSceneEvaluationHook {
    /// Called when evaluation enters the hook section range.
    fn begin(&mut self, sequence_id: u32, time: FFrameTime);

    /// Called on each evaluation update inside the range.
    fn update(&mut self, sequence_id: u32, time: FFrameTime);

    /// Called when evaluation leaves the hook section range.
    fn end(&mut self, sequence_id: u32, time: FFrameTime);

    /// Called for discrete trigger points at `time`.
    fn trigger(&mut self, sequence_id: u32, time: FFrameTime);
}
