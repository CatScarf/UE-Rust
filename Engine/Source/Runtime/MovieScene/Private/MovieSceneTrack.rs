use crate::movie_scene_section::UMovieSceneSection;
use crate::movie_scene_signed_object::UMovieSceneSignedObject;
use crate::movie_scene_track_evaluation_field::{
    FMovieSceneTrackEvaluationField, FMovieSceneTrackEvaluationFieldEntry,
};

/// Track evaluation options matching UE 6 FMovieSceneTrackEvalOptions.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneTrackEvalOptions {
    pub can_evaluate_nearest_section: bool,
    pub eval_nearest_section: bool,
    pub evaluate_in_preroll: bool,
    pub evaluate_in_postroll: bool,
}

/// Base Sequencer track holding sections and evaluation field matching UE 6 UMovieSceneTrack.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UMovieSceneTrack {
    pub base: UMovieSceneSignedObject,
    pub track_name: String,
    pub eval_options: FMovieSceneTrackEvalOptions,
    pub is_eval_disabled: bool,
    pub sections: Vec<UMovieSceneSection>,
    pub evaluation_field: FMovieSceneTrackEvaluationField,
}

impl UMovieSceneTrack {
    /// Construct a named track.
    pub fn new(track_name: impl Into<String>) -> Self {
        Self {
            track_name: track_name.into(),
            ..Self::default()
        }
    }

    /// Add a section and mark the track changed.
    pub fn add_section(&mut self, section: UMovieSceneSection) {
        self.sections.push(section);
        self.base.mark_as_changed();
    }

    /// Rebuild `evaluation_field` from active sections.
    pub fn update_evaluation_field(&mut self) {
        self.evaluation_field.entries.clear();
        for (idx, sec) in self.sections.iter().enumerate() {
            if sec.is_active {
                self.evaluation_field
                    .entries
                    .push(FMovieSceneTrackEvaluationFieldEntry {
                        section_index: idx,
                        range: sec.section_range,
                        forced_time: None,
                        priority: sec.overlap_priority as i16,
                        flags: 0,
                    });
            }
        }
    }
}
