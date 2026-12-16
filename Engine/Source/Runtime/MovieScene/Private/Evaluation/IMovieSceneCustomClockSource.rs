use crate::movie_scene_channel::{FFrameNumber, FFrameTime};

/// Custom Sequencer clock source interface matching UE 6 IMovieSceneCustomClockSource.
pub trait IMovieSceneCustomClockSource {
    /// Advance clock by `delta_seconds` and return current frame time.
    fn on_tick(&mut self, delta_seconds: f32, play_rate: f32) -> FFrameTime;

    /// Notify clock of playback start at `current_time`.
    fn on_start_playing(&mut self, current_time: FFrameTime);

    /// Notify clock of playback stop at `current_time`.
    fn on_stop_playing(&mut self, current_time: FFrameTime);

    /// Request frame time corresponding to `current_time`.
    fn on_request_current_time(&self, current_time: FFrameTime, play_rate: f32) -> FFrameTime {
        let _ = play_rate;
        FFrameTime::from_frame(current_time.frame_number.0)
    }

    /// Return clock tick resolution numerator.
    fn get_tick_resolution(&self) -> FFrameNumber {
        FFrameNumber(24000)
    }
}
