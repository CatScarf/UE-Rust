use crate::movie_scene_nameable_track::UMovieSceneNameableTrack;
use crate::movie_scene_sub_section::UMovieSceneSubSection;

/// Track holding nested sub-sequence sections matching UE 6 UMovieSceneSubTrack.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneSubTrack {
    pub base: UMovieSceneNameableTrack,
    pub sub_sections: Vec<UMovieSceneSubSection>,
}
