use crate::movie_scene_channel::{FFrameRate, FFrameTime};
use crate::movie_scene_time_helpers::FMovieSceneFrameRange;

/// Playback direction enumeration matching UE 6 EPlayDirection.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EPlayDirection {
    #[default]
    Forwards = 0,
    Backwards = 1,
}

/// Evaluation sweep range matching UE 6 FMovieSceneEvaluationRange.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FMovieSceneEvaluationRange {
    pub current_time: FFrameTime,
    pub previous_time: FFrameTime,
    pub direction: EPlayDirection,
    pub time_is_clamped: bool,
}

impl FMovieSceneEvaluationRange {
    /// Create an evaluation range sweeping from `previous_time` to `current_time`.
    pub fn from_sweep(previous_time: FFrameTime, current_time: FFrameTime) -> Self {
        let direction = if current_time.as_decimal() >= previous_time.as_decimal() {
            EPlayDirection::Forwards
        } else {
            EPlayDirection::Backwards
        };
        Self {
            current_time,
            previous_time,
            direction,
            time_is_clamped: false,
        }
    }

    /// Return traversed tick span.
    pub fn traversed_ticks(&self) -> f64 {
        (self.current_time.as_decimal() - self.previous_time.as_decimal()).abs()
    }
}

/// Playback cursor helper matching UE 6 FMovieScenePlaybackPosition.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FMovieScenePlaybackPosition {
    pub input_rate: FFrameRate,
    pub output_rate: FFrameRate,
    pub current_position: FFrameTime,
    pub previous_position: FFrameTime,
}

impl FMovieScenePlaybackPosition {
    /// Jump cursor directly to `new_position` without sweeping intermediate events.
    pub fn jump_to(&mut self, new_position: FFrameTime) -> FMovieSceneEvaluationRange {
        self.previous_position = new_position;
        self.current_position = new_position;
        FMovieSceneEvaluationRange::from_sweep(new_position, new_position)
    }

    /// Advance cursor continuously to `new_position` and emit the swept range.
    pub fn play_to(&mut self, new_position: FFrameTime) -> FMovieSceneEvaluationRange {
        self.previous_position = self.current_position;
        self.current_position = new_position;
        FMovieSceneEvaluationRange::from_sweep(self.previous_position, self.current_position)
    }

    /// Clamp current position inside `bounds`.
    pub fn clamp_to(&mut self, bounds: FMovieSceneFrameRange) {
        self.current_position =
            crate::movie_scene_time_helpers::clamp_to_discrete_range(self.current_position, bounds);
    }
}
