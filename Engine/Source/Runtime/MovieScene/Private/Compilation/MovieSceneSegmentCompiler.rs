use crate::movie_scene_channel::FFrameNumber;
use crate::movie_scene_section::UMovieSceneSection;
use crate::movie_scene_time_helpers::FMovieSceneFrameRange;

/// Compiled non-overlapping evaluation segment matching UE 6 FMovieSceneSegment.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneCompiledSegment {
    pub range: FMovieSceneFrameRange,
    pub section_indices: Vec<usize>,
}

/// Timeline segment splitter matching UE 6 FMovieSceneTrackSegmentCompiler.
pub struct FMovieSceneSegmentCompiler;

impl FMovieSceneSegmentCompiler {
    /// Partition active sections into disjoint frame intervals listing active section indices.
    pub fn compile(sections: &[UMovieSceneSection]) -> Vec<FMovieSceneCompiledSegment> {
        let mut boundaries: Vec<i32> = Vec::new();
        for sec in sections {
            if sec.is_active && sec.section_range.has_lower && sec.section_range.has_upper {
                boundaries.push(sec.section_range.lower.0);
                boundaries.push(sec.section_range.upper.0);
            }
        }
        boundaries.sort_unstable();
        boundaries.dedup();

        let mut segments = Vec::new();
        for pair in boundaries.windows(2) {
            let (lo, hi) = (pair[0], pair[1]);
            if lo >= hi {
                continue;
            }
            let mid = FFrameNumber(lo);
            let active: Vec<usize> = sections
                .iter()
                .enumerate()
                .filter(|(_, s)| s.is_active && s.section_range.contains(mid))
                .map(|(i, _)| i)
                .collect();
            if !active.is_empty() {
                segments.push(FMovieSceneCompiledSegment {
                    range: FMovieSceneFrameRange::new(lo, hi),
                    section_indices: active,
                });
            }
        }
        segments
    }
}
