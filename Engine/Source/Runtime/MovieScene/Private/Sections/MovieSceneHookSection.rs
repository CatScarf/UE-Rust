use crate::movie_scene_channel::FFrameNumber;
use crate::movie_scene_section::UMovieSceneSection;

/// Evaluation hook trigger section matching UE 6 UMovieSceneHookSection.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneHookSection {
    pub base: UMovieSceneSection,
    pub requires_ranged_hook: bool,
    pub requires_trigger_hooks: bool,
    pub trigger_times: Vec<FFrameNumber>,
}
