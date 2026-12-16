use crate::movie_scene_bool_section::UMovieSceneBoolSection;

/// Spawn lifetime control section matching UE 6 UMovieSceneSpawnSection.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneSpawnSection {
    pub base: UMovieSceneBoolSection,
}
