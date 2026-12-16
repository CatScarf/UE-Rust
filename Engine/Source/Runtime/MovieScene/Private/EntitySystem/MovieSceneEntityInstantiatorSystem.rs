use crate::movie_scene_entity_system::UMovieSceneEntitySystem;
use crate::movie_scene_entity_system_types::ESystemPhase;

/// Base ECS instantiator system matching UE 6 UMovieSceneEntityInstantiatorSystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UMovieSceneEntityInstantiatorSystem {
    pub base: UMovieSceneEntitySystem,
    pub instantiated_count: usize,
}

impl Default for UMovieSceneEntityInstantiatorSystem {
    /// Initialize instantiator system in Instantiation phase.
    fn default() -> Self {
        Self {
            base: UMovieSceneEntitySystem::new(
                "EntityInstantiatorSystem",
                ESystemPhase::Instantiation,
            ),
            instantiated_count: 0,
        }
    }
}
