/// Spawn section start behavior matching `ENiagaraSystemSpawnSectionStartBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSpawnSectionStartBehavior {
    #[default]
    Activate,
}

/// Spawn section evaluate behavior matching `ENiagaraSystemSpawnSectionEvaluateBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSpawnSectionEvaluateBehavior {
    #[default]
    ActivateIfInactive,
    None,
}

/// Spawn section end behavior matching `ENiagaraSystemSpawnSectionEndBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSpawnSectionEndBehavior {
    #[default]
    SetSystemInactive,
    Deactivate,
    None,
}

/// Age update mode matching `ENiagaraAgeUpdateMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraTrackAgeUpdateMode {
    #[default]
    TickDeltaTime,
    DesiredAge,
    DesiredAgeNoSeek,
}

/// Spawn section parameters compiled by `UMovieSceneNiagaraSystemTrack`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UMovieSceneNiagaraSystemSpawnSectionData {
    pub section_class: String,
    pub inclusive_start_frame: i32,
    pub exclusive_end_frame: i32,
    pub start_behavior: ENiagaraSpawnSectionStartBehavior,
    pub evaluate_behavior: ENiagaraSpawnSectionEvaluateBehavior,
    pub end_behavior: ENiagaraSpawnSectionEndBehavior,
    pub age_update_mode: ENiagaraTrackAgeUpdateMode,
    pub allow_scalability: bool,
}

/// Compiled track implementation produced by `UMovieSceneNiagaraSystemTrack::PostCompile`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FCompiledNiagaraSystemTrackImplementation {
    pub spawn_section_start_frame: i32,
    pub spawn_section_end_frame: i32,
    pub start_behavior: ENiagaraSpawnSectionStartBehavior,
    pub evaluate_behavior: ENiagaraSpawnSectionEvaluateBehavior,
    pub end_behavior: ENiagaraSpawnSectionEndBehavior,
    pub age_update_mode: ENiagaraTrackAgeUpdateMode,
    pub allow_scalability: bool,
}

/// Niagara system lifecycle MovieScene track matching UE `UMovieSceneNiagaraSystemTrack`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UMovieSceneNiagaraSystemTrack {
    pub shared_data_id: u32,
    pub sections: Vec<UMovieSceneNiagaraSystemSpawnSectionData>,
    pub compiled_implementation: Option<FCompiledNiagaraSystemTrackImplementation>,
    pub evaluation_tree_covers_all_frames: bool,
}

impl UMovieSceneNiagaraSystemTrack {
    /// Return true only for `"MovieSceneNiagaraSystemSpawnSection"` (`SupportsType`).
    pub fn supports_type(&self, section_class: &str) -> bool {
        section_class == "MovieSceneNiagaraSystemSpawnSection"
    }

    /// Create a default spawn section matching `CreateNewSection`.
    pub fn create_new_section(&self) -> UMovieSceneNiagaraSystemSpawnSectionData {
        UMovieSceneNiagaraSystemSpawnSectionData {
            section_class: "MovieSceneNiagaraSystemSpawnSection".to_string(),
            ..Default::default()
        }
    }

    /// Compile the first spawn section into track implementation matching `PostCompile`.
    pub fn post_compile(&mut self) -> bool {
        let Some(spawn) = self
            .sections
            .iter()
            .find(|s| s.section_class == "MovieSceneNiagaraSystemSpawnSection")
        else {
            self.compiled_implementation = None;
            return false;
        };
        self.compiled_implementation = Some(FCompiledNiagaraSystemTrackImplementation {
            spawn_section_start_frame: spawn.inclusive_start_frame,
            spawn_section_end_frame: spawn.exclusive_end_frame,
            start_behavior: spawn.start_behavior,
            evaluate_behavior: spawn.evaluate_behavior,
            end_behavior: spawn.end_behavior,
            age_update_mode: spawn.age_update_mode,
            allow_scalability: spawn.allow_scalability,
        });
        true
    }

    /// Populate evaluation tree covering all frames matching `PopulateEvaluationTree`.
    pub fn populate_evaluation_tree(&mut self) -> bool {
        self.evaluation_tree_covers_all_frames = true;
        true
    }
}
