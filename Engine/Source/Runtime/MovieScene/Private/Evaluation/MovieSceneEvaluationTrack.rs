use crate::movie_scene_eval_template::FMovieSceneEvalTemplate;
use crate::movie_scene_track_implementation::FMovieSceneTrackImplementation;

/// Evaluation priority method matching UE 6 EEvaluationMethod.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EEvaluationMethod {
    #[default]
    Static = 0,
    Swept = 1,
}

/// Compiled evaluation track holding child templates matching UE 6 FMovieSceneEvaluationTrack.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneEvaluationTrack {
    pub object_binding_id: u128,
    pub evaluation_priority: u16,
    pub evaluation_method: EEvaluationMethod,
    pub child_templates: Vec<FMovieSceneEvalTemplate>,
    pub track_template: FMovieSceneTrackImplementation,
    pub evaluate_in_preroll: bool,
    pub evaluate_in_postroll: bool,
}
