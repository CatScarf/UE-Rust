use crate::movie_scene_pre_animated_state_storage::FMovieScenePreAnimatedStateStorage;

/// Per-object pre-animated state storage matching UE 6 FPreAnimatedObjectStorage.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FMovieScenePreAnimatedObjectStorage {
    pub storage: FMovieScenePreAnimatedStateStorage,
}
