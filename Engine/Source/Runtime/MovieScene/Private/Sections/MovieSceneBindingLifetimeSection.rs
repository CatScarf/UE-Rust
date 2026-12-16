use crate::movie_scene_section::UMovieSceneSection;

/// Object binding activation lifetime section matching UE 6 UMovieSceneBindingLifetimeSection.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneBindingLifetimeSection {
    pub base: UMovieSceneSection,
}
