use crate::movie_scene_entity_instantiator_system::UMovieSceneEntityInstantiatorSystem;

/// SceneComponent binding instantiator matching UE 6 UMovieSceneBoundSceneComponentInstantiator.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneBoundSceneComponentInstantiator {
    pub base: UMovieSceneEntityInstantiatorSystem,
    pub bound_scene_components: usize,
}
