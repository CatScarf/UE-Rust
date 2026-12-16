/// Dynamic runtime binding resolver specification matching UE 6 FMovieSceneDynamicBinding.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneDynamicBinding {
    pub function_name: String,
    pub payload_variables: Vec<(String, String)>,
}

/// Resolution result returned by a dynamic binding function matching UE 6 FMovieSceneDynamicBindingResolveResult.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FMovieSceneDynamicBindingResolveResult {
    pub object_id: u64,
    pub is_possessed_object: bool,
}
