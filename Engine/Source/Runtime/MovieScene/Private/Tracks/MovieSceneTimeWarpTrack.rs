use crate::movie_scene_time_warp_section::UMovieSceneTimeWarpSection;
use crate::movie_scene_track::UMovieSceneTrack;

/// Track applying time-warp sections to a sequence matching UE 6 UMovieSceneTimeWarpTrack.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneTimeWarpTrack {
    pub base: UMovieSceneTrack,
    pub warp_sections: Vec<UMovieSceneTimeWarpSection>,
    pub is_actual_time_warp: bool,
}
