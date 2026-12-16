use crate::movie_scene_dynamic_binding::{
    FMovieSceneDynamicBinding, FMovieSceneDynamicBindingResolveResult,
};

/// Invoker dispatching dynamic binding callbacks matching UE 6 FMovieSceneDynamicBindingInvoker.
pub struct FMovieSceneDynamicBindingInvoker;

impl FMovieSceneDynamicBindingInvoker {
    /// Invoke a caller-provided resolver callback for `binding`.
    pub fn resolve_dynamic_binding<F>(
        binding: &FMovieSceneDynamicBinding,
        mut resolver: F,
    ) -> FMovieSceneDynamicBindingResolveResult
    where
        F: FnMut(&str) -> Option<u64>,
    {
        if binding.function_name.is_empty() {
            return FMovieSceneDynamicBindingResolveResult::default();
        }
        match resolver(&binding.function_name) {
            Some(object_id) => FMovieSceneDynamicBindingResolveResult {
                object_id,
                is_possessed_object: true,
            },
            None => FMovieSceneDynamicBindingResolveResult::default(),
        }
    }
}
