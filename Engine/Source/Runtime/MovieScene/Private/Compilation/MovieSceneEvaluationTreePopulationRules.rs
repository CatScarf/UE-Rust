use crate::movie_scene_section::UMovieSceneSection;
use crate::movie_scene_segment_compiler::{FMovieSceneCompiledSegment, FMovieSceneSegmentCompiler};

/// Evaluation tree population strategy matching UE 6 MovieSceneEvaluationTreePopulationRules.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMovieSceneTreePopulationRule {
    #[default]
    Blended = 0,
    HighPass = 1,
    HighPassPerRow = 2,
}

/// Populate evaluation segments according to `rule`.
pub fn populate_evaluation_segments(
    sections: &[UMovieSceneSection],
    rule: EMovieSceneTreePopulationRule,
) -> Vec<FMovieSceneCompiledSegment> {
    let mut segments = FMovieSceneSegmentCompiler::compile(sections);
    if rule == EMovieSceneTreePopulationRule::HighPass {
        for seg in &mut segments {
            if let Some(&best) = seg
                .section_indices
                .iter()
                .max_by_key(|&&idx| sections[idx].overlap_priority)
            {
                seg.section_indices = vec![best];
            }
        }
    }
    segments
}
