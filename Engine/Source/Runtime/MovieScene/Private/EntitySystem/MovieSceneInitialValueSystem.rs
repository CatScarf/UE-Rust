use crate::movie_scene_entity_system::UMovieSceneEntitySystem;
use crate::movie_scene_entity_system_types::ESystemPhase;
use crate::movie_scene_initial_value_cache::FInitialValueCache;

/// ECS system capturing initial property values during Instantiation matching UE 6 UMovieSceneGenericBoundObjectInstantiator / InitialValueSystem.
#[derive(Debug, Clone, PartialEq)]
pub struct UMovieSceneInitialValueSystem {
    pub base: UMovieSceneEntitySystem,
    pub cache: FInitialValueCache,
}

impl Default for UMovieSceneInitialValueSystem {
    /// Initialize initial value system in Instantiation phase.
    fn default() -> Self {
        Self {
            base: UMovieSceneEntitySystem::new("InitialValueSystem", ESystemPhase::Instantiation),
            cache: FInitialValueCache::default(),
        }
    }
}
