use crate::movie_scene_channel::FFrameRate;
use crate::movie_scene_time_controller::FMovieSceneTimeController;

/// Default tick-driven sequence clock matching UE 6 UMovieSceneClock.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneClock {
    pub clock_name: String,
    pub is_external: bool,
    pub custom_clock_source_path: String,
}

impl UMovieSceneClock {
    /// Construct a fresh FMovieSceneTimeController configured for `display_rate`.
    pub fn make_time_controller(&self, display_rate: FFrameRate) -> FMovieSceneTimeController {
        FMovieSceneTimeController {
            display_rate,
            play_rate: 1.0,
            ..FMovieSceneTimeController::default()
        }
    }
}
