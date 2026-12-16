/// Serialization version constants matching UE 6 FMovieSceneEvaluationCustomVersion.
pub struct FMovieSceneEvaluationCustomVersion;

impl FMovieSceneEvaluationCustomVersion {
    pub const BEFORE_CUSTOM_VERSION_WAS_ADDED: i32 = 0;
    pub const ADD_SECTION_EVALUATION_DATA: i32 = 1;
    pub const ENTITY_MANAGER_EVALUATION: i32 = 2;
    pub const LATEST_VERSION: i32 = 2;
}
