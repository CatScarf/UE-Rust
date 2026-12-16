use crate::movie_scene_time_warp_variant::FMovieSceneTimeWarpVariant;

/// Sequence-level stack of time-warp sources matching UE 6 UMovieSceneTimeWarpDecoration.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneTimeWarpDecoration {
    pub sources: Vec<FMovieSceneTimeWarpVariant>,
}

impl UMovieSceneTimeWarpDecoration {
    /// Evaluate stacked time warps sequentially on `in_time`.
    pub fn evaluate_stack(&self, in_time: f64) -> f64 {
        self.sources
            .iter()
            .fold(in_time, |t, warp| warp.evaluate(t))
    }
}
