use crate::movie_scene_channel::FFrameNumber;
use crate::movie_scene_time_helpers::FMovieSceneFrameRange;

/// Compiled track-group entry in an evaluation field matching UE 6 FMovieSceneEvaluationGroup.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEvaluationGroup {
    pub track_indices: Vec<(u32, usize)>,
}

/// Compiled frame-indexed evaluation field matching UE 6 FMovieSceneEvaluationField.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEvaluationField {
    pub ranges: Vec<FMovieSceneFrameRange>,
    pub groups: Vec<FMovieSceneEvaluationGroup>,
}

impl FMovieSceneEvaluationField {
    /// Append a range and its evaluation group.
    pub fn add(&mut self, range: FMovieSceneFrameRange, group: FMovieSceneEvaluationGroup) {
        self.ranges.push(range);
        self.groups.push(group);
    }

    /// Return index of the evaluation group covering `frame`.
    pub fn get_segment_from_time(&self, frame: FFrameNumber) -> Option<usize> {
        self.ranges.iter().position(|r| r.contains(frame))
    }
}
