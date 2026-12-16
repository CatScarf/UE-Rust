use crate::movie_scene_compiled_data_manager::FMovieSceneCompiledDataID;

/// Runtime handle pairing a player instance with compiled evaluation data matching UE 6 FMovieSceneRootEvaluationTemplateInstance.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneRootEvaluationTemplateInstance {
    pub compiled_data_id: FMovieSceneCompiledDataID,
    pub root_sequence_name: String,
    pub instance_handle: u32,
    pub is_initialized: bool,
}

impl FMovieSceneRootEvaluationTemplateInstance {
    /// Initialize template instance for `sequence_name` and `compiled_data_id`.
    pub fn initialize(
        &mut self,
        sequence_name: impl Into<String>,
        compiled_data_id: FMovieSceneCompiledDataID,
    ) {
        self.root_sequence_name = sequence_name.into();
        self.compiled_data_id = compiled_data_id;
        self.is_initialized = true;
    }

    /// Tear down instance state.
    pub fn tear_down(&mut self) {
        self.is_initialized = false;
    }
}
