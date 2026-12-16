use crate::movie_scene_bool_channel::FMovieSceneBoolChannel;
use crate::movie_scene_channel::FFrameTime;
use crate::movie_scene_section::UMovieSceneSection;

/// Boolean track section matching UE 6 UMovieSceneBoolSection.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneBoolSection {
    pub base: UMovieSceneSection,
    pub bool_curve: FMovieSceneBoolChannel,
}

impl UMovieSceneBoolSection {
    /// Evaluate the section's boolean channel at `time`.
    pub fn evaluate(&self, time: FFrameTime) -> Option<bool> {
        self.bool_curve.evaluate(time)
    }
}
