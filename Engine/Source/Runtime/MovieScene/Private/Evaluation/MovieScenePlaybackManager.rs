use crate::movie_scene_channel::{FFrameRate, FFrameTime};
use crate::movie_scene_playback::{
    EPlayDirection, FMovieSceneEvaluationRange, FMovieScenePlaybackPosition,
};
use crate::movie_scene_time_controller::EMovieScenePlayerStatus;
use crate::movie_scene_time_helpers::FMovieSceneFrameRange;

/// Standalone Sequencer playback state machine matching UE 6 FMovieScenePlaybackManager.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieScenePlaybackManager {
    pub position: FMovieScenePlaybackPosition,
    pub effective_range: FMovieSceneFrameRange,
    pub status: EMovieScenePlayerStatus,
    pub play_rate: f64,
    pub num_loops_to_play: i32,
    pub num_loops_completed: i32,
    pub ping_pong_playback: bool,
    pub direction: EPlayDirection,
}

impl FMovieScenePlaybackManager {
    /// Initialize playback manager with range and tick rate.
    pub fn initialize(&mut self, range: FMovieSceneFrameRange, rate: FFrameRate) {
        self.effective_range = range;
        self.position.input_rate = rate;
        self.position.output_rate = rate;
        self.position.jump_to(FFrameTime::from_frame(range.lower.0));
        self.play_rate = 1.0;
    }

    /// Advance playback by `delta_seconds` and emit swept evaluation range.
    pub fn update(&mut self, delta_seconds: f32) -> FMovieSceneEvaluationRange {
        if self.status != EMovieScenePlayerStatus::Playing {
            return FMovieSceneEvaluationRange::from_sweep(
                self.position.current_position,
                self.position.current_position,
            );
        }
        let signed = if self.direction == EPlayDirection::Backwards {
            -self.play_rate
        } else {
            self.play_rate
        };
        let dt_ticks = self
            .position
            .output_rate
            .as_frame_time(delta_seconds as f64 * signed)
            .as_decimal();
        let raw_next = self.position.current_position.as_decimal() + dt_ticks;
        let lo = self.effective_range.lower.0 as f64;
        let hi = self.effective_range.upper.0 as f64;
        let clamped = raw_next.clamp(lo, hi);
        if (self.direction == EPlayDirection::Forwards && raw_next >= hi)
            || (self.direction == EPlayDirection::Backwards && raw_next <= lo)
        {
            if self.ping_pong_playback {
                self.direction = if self.direction == EPlayDirection::Forwards {
                    EPlayDirection::Backwards
                } else {
                    EPlayDirection::Forwards
                };
            }
            self.num_loops_completed += 1;
            if self.num_loops_to_play >= 0 && self.num_loops_completed > self.num_loops_to_play {
                self.status = EMovieScenePlayerStatus::Stopped;
            }
        }
        self.position.play_to(FFrameTime::from_decimal(clamped))
    }
}
