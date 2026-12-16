use crate::movie_scene_entity_system::UMovieSceneEntitySystem;
use crate::movie_scene_entity_system_types::ESystemPhase;

/// ECS system driving pre-animated state capture and restoration matching UE 6 UMovieSceneRestorePreAnimatedStateSystem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UMovieSceneRestorePreAnimatedStateSystem {
    pub base: UMovieSceneEntitySystem,
    pub restored_entities: usize,
}

impl Default for UMovieSceneRestorePreAnimatedStateSystem {
    /// Initialize pre-animated state restoration system in Finalization phase.
    fn default() -> Self {
        Self {
            base: UMovieSceneEntitySystem::new(
                "RestorePreAnimatedStateSystem",
                ESystemPhase::Finalization,
            ),
            restored_entities: 0,
        }
    }
}
