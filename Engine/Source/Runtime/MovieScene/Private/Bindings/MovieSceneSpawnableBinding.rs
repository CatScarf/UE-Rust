use crate::movie_scene_custom_binding::UMovieSceneCustomBinding;
use crate::movie_scene_spawnable::ESpawnOwnership;

/// Custom spawnable binding base matching UE 6 UMovieSceneSpawnableBindingBase.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneSpawnableBindingBase {
    pub base: UMovieSceneCustomBinding,
    pub spawn_ownership: ESpawnOwnership,
    pub continuously_respawn: bool,
}
