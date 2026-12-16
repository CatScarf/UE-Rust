use crate::movie_scene_channel::FFrameTime;
use crate::movie_scene_time_warp_variant::FMovieSceneTimeWarpVariant;

/// Linear time scale + offset segment matching UE 6 FMovieSceneTimeTransform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FMovieSceneTimeTransform {
    pub time_scale: f32,
    pub offset: FFrameTime,
}

impl Default for FMovieSceneTimeTransform {
    /// Identity time transform (`scale = 1.0`, `offset = 0`).
    fn default() -> Self {
        Self {
            time_scale: 1.0,
            offset: FFrameTime::default(),
        }
    }
}

impl FMovieSceneTimeTransform {
    /// Transform `in_time` by `in_time * time_scale + offset`.
    pub fn transform_time(&self, in_time: FFrameTime) -> FFrameTime {
        FFrameTime::from_decimal(
            in_time.as_decimal() * (self.time_scale as f64) + self.offset.as_decimal(),
        )
    }
}

/// Hierarchical sequence time transform combining linear transform and nested warps matching UE 6 FMovieSceneSequenceTransform.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieSceneSequenceTransform {
    pub linear_transform: FMovieSceneTimeTransform,
    pub nested_transforms: Vec<FMovieSceneTimeWarpVariant>,
}

impl FMovieSceneSequenceTransform {
    /// Transform root time into local sequence time.
    pub fn transform_time(&self, root_time: FFrameTime) -> FFrameTime {
        let mut t = self.linear_transform.transform_time(root_time).as_decimal();
        for warp in &self.nested_transforms {
            t = warp.evaluate(t);
        }
        FFrameTime::from_decimal(t)
    }

    /// Return true when no scale, offset, or nested warp is applied.
    pub fn is_identity(&self) -> bool {
        (self.linear_transform.time_scale - 1.0).abs() <= 1e-6
            && self.linear_transform.offset.as_decimal().abs() <= 1e-6
            && self.nested_transforms.is_empty()
    }
}
