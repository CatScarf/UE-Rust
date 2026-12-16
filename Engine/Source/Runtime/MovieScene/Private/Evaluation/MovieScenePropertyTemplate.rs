use crate::movie_scene_eval_template::FMovieSceneEvalTemplate;
use crate::movie_scene_property_binding::FMovieScenePropertyBinding;

/// Property-animating evaluation template base matching UE 6 FMovieScenePropertySectionTemplate.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieScenePropertySectionTemplate {
    pub base: FMovieSceneEvalTemplate,
    pub property_data: FMovieScenePropertyBinding,
}
