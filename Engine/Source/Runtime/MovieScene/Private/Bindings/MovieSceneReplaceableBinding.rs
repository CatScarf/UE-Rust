use crate::movie_scene_custom_binding::UMovieSceneCustomBinding;

/// Replaceable runtime binding with editor preview fallback matching UE 6 UMovieSceneReplaceableBindingBase.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UMovieSceneReplaceableBindingBase {
    pub base: UMovieSceneCustomBinding,
    pub preview_spawnable_name: String,
    pub resolved_actor_id: Option<u64>,
}

impl UMovieSceneReplaceableBindingBase {
    /// Return resolved runtime actor ID if bound.
    pub fn resolve_runtime_object(&self) -> Option<u64> {
        self.resolved_actor_id
    }
}
