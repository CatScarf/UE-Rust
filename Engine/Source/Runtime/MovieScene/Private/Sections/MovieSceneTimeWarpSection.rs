use crate::movie_scene_section::UMovieSceneSection;
use crate::movie_scene_time_warp_variant::FMovieSceneTimeWarpVariant;

/// Timeline-wide time-warp section matching UE 6 UMovieSceneTimeWarpSection.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneTimeWarpSection {
    pub base: UMovieSceneSection,
    pub time_warp: FMovieSceneTimeWarpVariant,
}
