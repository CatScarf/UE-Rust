use crate::movie_scene_channel::{FFrameNumber, FFrameTime};
use crate::movie_scene_time_warp_channel::{ETimeWarpChannelDomain, FMovieSceneTimeWarpChannel};
use crate::movie_scene_time_warp_getter::UMovieSceneTimeWarpGetter;

/// Anchor mode for play rate integration matching UE 6 EMovieScenePlayRateCurveAnchorMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMovieScenePlayRateCurveAnchorMode {
    #[default]
    SectionRelative = 0,
    Manual = 1,
}

/// Integrable play-rate curve matching UE 6 UMovieScenePlayRateCurve.
#[derive(Debug, Clone, PartialEq)]
pub struct UMovieScenePlayRateCurve {
    pub base: UMovieSceneTimeWarpGetter,
    pub play_rate: FMovieSceneTimeWarpChannel,
    pub playback_start_frame: FFrameNumber,
    pub anchor_mode: EMovieScenePlayRateCurveAnchorMode,
}

impl Default for UMovieScenePlayRateCurve {
    /// Initialize play-rate curve in PlayRate domain with default rate `1.0`.
    fn default() -> Self {
        Self {
            base: UMovieSceneTimeWarpGetter::default(),
            play_rate: FMovieSceneTimeWarpChannel {
                domain: ETimeWarpChannelDomain::PlayRate,
                default_value: 1.0,
                has_default_value: true,
                ..FMovieSceneTimeWarpChannel::default()
            },
            playback_start_frame: FFrameNumber(0),
            anchor_mode: EMovieScenePlayRateCurveAnchorMode::SectionRelative,
        }
    }
}

impl UMovieScenePlayRateCurve {
    /// Evaluate integrated warped time from `playback_start_frame` to `in_time` via midpoint quadrature.
    pub fn remap_time(&self, in_time: FFrameTime) -> FFrameTime {
        if self.base.muted {
            return in_time;
        }
        let start = self.playback_start_frame.0 as f64;
        let end = in_time.as_decimal();
        let steps = 16usize;
        let dt = (end - start) / (steps as f64);
        let mut accum = start;
        for i in 0..steps {
            let mid = start + (i as f64 + 0.5) * dt;
            let rate = self
                .play_rate
                .evaluate(FFrameTime::from_decimal(mid))
                .unwrap_or(1.0);
            accum += rate * dt;
        }
        FFrameTime::from_decimal(accum)
    }
}
