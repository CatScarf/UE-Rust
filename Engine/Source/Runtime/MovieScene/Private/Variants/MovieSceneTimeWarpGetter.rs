use crate::movie_scene_channel::FFrameTime;
use crate::movie_scene_signed_object::UMovieSceneSignedObject;

/// Abstract dynamic time-warp evaluator matching UE 6 UMovieSceneTimeWarpGetter.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneTimeWarpGetter {
    pub base: UMovieSceneSignedObject,
    pub muted: bool,
}

impl UMovieSceneTimeWarpGetter {
    /// Remap `unwarped_time` using identity fallback when muted.
    pub fn remap_time_identity(&self, unwarped_time: FFrameTime) -> FFrameTime {
        unwarped_time
    }
}
