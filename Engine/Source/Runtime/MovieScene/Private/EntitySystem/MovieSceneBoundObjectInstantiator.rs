use crate::movie_scene_entity_instantiator_system::UMovieSceneEntityInstantiatorSystem;

/// Generic UObject binding instantiator matching UE 6 UMovieSceneGenericBoundObjectInstantiator.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneGenericBoundObjectInstantiator {
    pub base: UMovieSceneEntityInstantiatorSystem,
    pub resolved_bindings: usize,
}
