use crate::movie_scene_section::UMovieSceneSection;
use crate::movie_scene_section_timing_parameters::FMovieSceneSectionTimingParametersFrames;

/// Nested sub-sequence reference section matching UE 6 UMovieSceneSubSection.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneSubSection {
    pub base: UMovieSceneSection,
    pub parameters: FMovieSceneSectionTimingParametersFrames,
    pub sub_sequence_name: String,
    pub network_mask: u8,
}
