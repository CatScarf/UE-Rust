use crate::movie_scene_channel::FFrameTime;
use crate::movie_scene_time_warp_channel::FMovieSceneTimeWarpChannel;
use crate::movie_scene_time_warp_getter::UMovieSceneTimeWarpGetter;

/// Explicit time-remapping curve matching UE 6 UMovieSceneTimeWarpCurve.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneTimeWarpCurve {
    pub base: UMovieSceneTimeWarpGetter,
    pub channel: FMovieSceneTimeWarpChannel,
}

impl UMovieSceneTimeWarpCurve {
    /// Evaluate warped frame time at `unwarped_time`.
    pub fn remap_time(&self, unwarped_time: FFrameTime) -> FFrameTime {
        if self.base.muted {
            return unwarped_time;
        }
        self.channel
            .evaluate(unwarped_time)
            .map(FFrameTime::from_decimal)
            .unwrap_or(unwarped_time)
    }
}
