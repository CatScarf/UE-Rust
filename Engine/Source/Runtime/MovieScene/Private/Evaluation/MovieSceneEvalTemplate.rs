use crate::movie_scene_section::EMovieSceneCompletionMode;

/// Evaluation template metadata matching UE 6 FMovieSceneEvalTemplate.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEvalTemplate {
    pub completion_mode: EMovieSceneCompletionMode,
    pub source_section_index: usize,
    pub enable_overrides: u16,
}

impl FMovieSceneEvalTemplate {
    /// Return true when this template requires tear-down notification.
    pub fn has_overrides(&self, flag: u16) -> bool {
        (self.enable_overrides & flag) != 0
    }
}
