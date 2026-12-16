use crate::movie_scene_entity_system::UMovieSceneEntitySystem;
use crate::movie_scene_entity_system_types::ESystemPhase;

/// Binding activation/deactivation ECS system matching UE 6 UMovieSceneBindingLifetimeSystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UMovieSceneBindingLifetimeSystem {
    pub base: UMovieSceneEntitySystem,
    pub active_binding_guids: Vec<u128>,
}

impl Default for UMovieSceneBindingLifetimeSystem {
    /// Initialize binding lifetime system in Spawn phase.
    fn default() -> Self {
        Self {
            base: UMovieSceneEntitySystem::new("BindingLifetimeSystem", ESystemPhase::Spawn),
            active_binding_guids: Vec::new(),
        }
    }
}
