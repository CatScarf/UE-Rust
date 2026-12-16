use crate::movie_scene_channel::{FFrameRate, FFrameTime};

/// Sequence playback status matching UE 6 EMovieScenePlayerStatus.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMovieScenePlayerStatus {
    #[default]
    Stopped = 0,
    Playing = 1,
    Scrubbing = 2,
    Jumping = 3,
    Stepping = 4,
    Paused = 5,
}

/// Abstract time controller driving sequence playback time matching UE 6 FMovieSceneTimeController.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneTimeController {
    pub current_time: FFrameTime,
    pub display_rate: FFrameRate,
    pub play_rate: f64,
    pub status: EMovieScenePlayerStatus,
    pub accumulated_seconds: f64,
}

impl FMovieSceneTimeController {
    /// Start playback from `start_time` at `display_rate`.
    pub fn start_playing(&mut self, start_time: FFrameTime, display_rate: FFrameRate) {
        self.current_time = start_time;
        self.display_rate = display_rate;
        self.status = EMovieScenePlayerStatus::Playing;
    }

    /// Stop playback and reset status.
    pub fn stop_playing(&mut self) {
        self.status = EMovieScenePlayerStatus::Stopped;
    }

    /// Advance tick-based time controller by `delta_seconds` scaled by `play_rate`.
    pub fn tick(&mut self, delta_seconds: f32, play_rate: f32) -> FFrameTime {
        self.play_rate = play_rate as f64;
        if self.status == EMovieScenePlayerStatus::Playing {
            let dt = (delta_seconds as f64) * (play_rate as f64);
            self.accumulated_seconds += dt;
            let delta_ticks = self.display_rate.as_frame_time(dt).as_decimal();
            self.current_time =
                FFrameTime::from_decimal(self.current_time.as_decimal() + delta_ticks);
        }
        self.current_time
    }
}
