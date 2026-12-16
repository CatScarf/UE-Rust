use crate::movie_scene_channel::FFrameNumber;
use crate::movie_scene_section::UMovieSceneSection;

/// Common section lookup and sorting helpers matching UE 6 MovieSceneHelpers.
pub struct FMovieSceneHelpers;

impl FMovieSceneHelpers {
    /// Find the highest-priority active section overlapping `time`.
    pub fn find_section_at_time(
        sections: &[UMovieSceneSection],
        time: FFrameNumber,
    ) -> Option<&UMovieSceneSection> {
        sections
            .iter()
            .filter(|s| s.is_active && s.section_range.contains(time))
            .max_by_key(|s| s.overlap_priority)
    }

    /// Sort sections in-place by row index, then lower frame bound.
    pub fn sort_consecutively(sections: &mut [UMovieSceneSection]) {
        sections.sort_by_key(|s| (s.row_index, s.section_range.lower.0));
    }
}
