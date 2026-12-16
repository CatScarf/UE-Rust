use crate::movie_scene_section::UMovieSceneSection;

/// Compiler section blending rule helpers matching UE 6 MovieSceneSegmentCompilerRules.
pub struct FMovieSceneCompilerRules;

impl FMovieSceneCompilerRules {
    /// Keep only highest-priority non-overlapping sections (BlendFirst / HighPass filter).
    pub fn keep_highest_priority(sections: &mut Vec<UMovieSceneSection>) {
        if sections.len() <= 1 {
            return;
        }
        let max_prio = sections
            .iter()
            .map(|s| s.overlap_priority)
            .max()
            .unwrap_or(0);
        sections.retain(|s| s.overlap_priority == max_prio);
    }

    /// Sort sections by row index then overlap priority descending.
    pub fn sort_by_row_and_priority(sections: &mut [UMovieSceneSection]) {
        sections.sort_by_key(|s| (s.row_index, std::cmp::Reverse(s.overlap_priority)));
    }
}
