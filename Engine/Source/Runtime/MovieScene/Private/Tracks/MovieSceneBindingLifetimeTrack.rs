use crate::movie_scene_binding_lifetime_section::UMovieSceneBindingLifetimeSection;
use crate::movie_scene_track::UMovieSceneTrack;

/// Track controlling object binding lifetime sections matching UE 6 UMovieSceneBindingLifetimeTrack.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneBindingLifetimeTrack {
    pub base: UMovieSceneTrack,
    pub lifetime_sections: Vec<UMovieSceneBindingLifetimeSection>,
}
