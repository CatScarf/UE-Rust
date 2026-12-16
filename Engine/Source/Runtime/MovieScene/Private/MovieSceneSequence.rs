use crate::movie_scene::UMovieScene;
use crate::movie_scene_section::EMovieSceneCompletionMode;
use crate::movie_scene_signed_object::UMovieSceneSignedObject;

/// Base playable Sequencer asset matching UE 6 UMovieSceneSequence.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneSequence {
    pub base: UMovieSceneSignedObject,
    pub sequence_name: String,
    pub movie_scene: UMovieScene,
    pub default_completion_mode: EMovieSceneCompletionMode,
    pub parent_contexts_are_significant: bool,
    pub playable_directly: bool,
}

impl UMovieSceneSequence {
    /// Create a directly playable sequence asset with `sequence_name`.
    pub fn new(sequence_name: impl Into<String>) -> Self {
        Self {
            sequence_name: sequence_name.into(),
            playable_directly: true,
            ..Self::default()
        }
    }
}
