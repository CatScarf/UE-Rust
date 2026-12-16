use crate::movie_scene_niagara_system_track::{
    ENiagaraSpawnSectionEndBehavior, ENiagaraSpawnSectionEvaluateBehavior,
    ENiagaraSpawnSectionStartBehavior, ENiagaraTrackAgeUpdateMode,
};

/// MovieScene section completion behavior matching `EMovieSceneCompletionMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EMovieSceneSpawnCompletionMode {
    KeepState,
    #[default]
    RestoreState,
    ProjectDefault,
}

/// Niagara system spawn section matching UE `UMovieSceneNiagaraSystemSpawnSection`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UMovieSceneNiagaraSystemSpawnSection {
    pub completion_mode: EMovieSceneSpawnCompletionMode,
    pub section_start_behavior: ENiagaraSpawnSectionStartBehavior,
    pub section_evaluate_behavior: ENiagaraSpawnSectionEvaluateBehavior,
    pub section_end_behavior: ENiagaraSpawnSectionEndBehavior,
    pub age_update_mode: ENiagaraTrackAgeUpdateMode,
    pub allow_scalability: bool,
}

impl Default for UMovieSceneNiagaraSystemSpawnSection {
    /// Construct spawn section with UE constructor defaults.
    fn default() -> Self {
        Self {
            completion_mode: EMovieSceneSpawnCompletionMode::RestoreState,
            section_start_behavior: ENiagaraSpawnSectionStartBehavior::Activate,
            section_evaluate_behavior: ENiagaraSpawnSectionEvaluateBehavior::ActivateIfInactive,
            section_end_behavior: ENiagaraSpawnSectionEndBehavior::SetSystemInactive,
            age_update_mode: ENiagaraTrackAgeUpdateMode::TickDeltaTime,
            allow_scalability: false,
        }
    }
}

impl UMovieSceneNiagaraSystemSpawnSection {
    /// Return section start behavior matching `GetSectionStartBehavior`.
    pub fn get_section_start_behavior(&self) -> ENiagaraSpawnSectionStartBehavior {
        self.section_start_behavior
    }

    /// Set section start behavior matching `SetSectionStartBehavior`.
    pub fn set_section_start_behavior(&mut self, behavior: ENiagaraSpawnSectionStartBehavior) {
        self.section_start_behavior = behavior;
    }

    /// Return section evaluate behavior matching `GetSectionEvaluateBehavior`.
    pub fn get_section_evaluate_behavior(&self) -> ENiagaraSpawnSectionEvaluateBehavior {
        self.section_evaluate_behavior
    }

    /// Set section evaluate behavior matching `SetSectionEvaluateBehavior`.
    pub fn set_section_evaluate_behavior(
        &mut self,
        behavior: ENiagaraSpawnSectionEvaluateBehavior,
    ) {
        self.section_evaluate_behavior = behavior;
    }

    /// Return section end behavior matching `GetSectionEndBehavior`.
    pub fn get_section_end_behavior(&self) -> ENiagaraSpawnSectionEndBehavior {
        self.section_end_behavior
    }

    /// Set section end behavior matching `SetSectionEndBehavior`.
    pub fn set_section_end_behavior(&mut self, behavior: ENiagaraSpawnSectionEndBehavior) {
        self.section_end_behavior = behavior;
    }

    /// Return age update mode matching `GetAgeUpdateMode`.
    pub fn get_age_update_mode(&self) -> ENiagaraTrackAgeUpdateMode {
        self.age_update_mode
    }

    /// Set age update mode matching `SetAgeUpdateMode`.
    pub fn set_age_update_mode(&mut self, mode: ENiagaraTrackAgeUpdateMode) {
        self.age_update_mode = mode;
    }

    /// Return whether scalability is allowed during Sequencer playback (`GetAllowScalability`).
    pub fn get_allow_scalability(&self) -> bool {
        self.allow_scalability
    }

    /// Set whether scalability is allowed during Sequencer playback (`SetAllowScalability`).
    pub fn set_allow_scalability(&mut self, allow: bool) {
        self.allow_scalability = allow;
    }
}
