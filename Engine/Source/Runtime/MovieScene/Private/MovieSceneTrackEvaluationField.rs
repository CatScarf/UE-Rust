use crate::movie_scene_time_helpers::FMovieSceneFrameRange;

/// Single compiled section activation entry matching UE 6 FMovieSceneTrackEvaluationFieldEntry.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneTrackEvaluationFieldEntry {
    pub section_index: usize,
    pub range: FMovieSceneFrameRange,
    pub forced_time: Option<i32>,
    pub priority: i16,
    pub flags: u8,
}

/// Precompiled per-track section evaluation interval table matching UE 6 FMovieSceneTrackEvaluationField.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneTrackEvaluationField {
    pub entries: Vec<FMovieSceneTrackEvaluationFieldEntry>,
}

impl FMovieSceneTrackEvaluationField {
    /// Return all entries overlapping `frame` ordered by descending priority.
    pub fn query_frame(&self, frame: i32) -> Vec<FMovieSceneTrackEvaluationFieldEntry> {
        let mut hits: Vec<_> = self
            .entries
            .iter()
            .copied()
            .filter(|e| {
                e.range
                    .contains(crate::movie_scene_channel::FFrameNumber(frame))
            })
            .collect();
        hits.sort_by_key(|e| std::cmp::Reverse(e.priority));
        hits
    }
}
