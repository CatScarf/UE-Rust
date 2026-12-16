use crate::niagara_component::{ENiagaraAgeUpdateMode, ENiagaraExecutionState};

/// Minimum desired-age rounding resolution matching `FNiagaraSystemUpdateDesiredAgeExecutionToken::MinAgeResolution`.
pub const MIN_AGE_RESOLUTION: f32 = 10_000.0;

/// Behavior when Sequencer evaluates at or before the spawn section start matching `ENiagaraSystemSpawnSectionStartBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSystemSpawnSectionStartBehavior {
    #[default]
    Activate,
}

/// Behavior while evaluating inside the spawn section matching `ENiagaraSystemSpawnSectionEvaluateBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSystemSpawnSectionEvaluateBehavior {
    ActivateIfInactive,
    #[default]
    None,
}

/// Behavior after the spawn section end frame matching `ENiagaraSystemSpawnSectionEndBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSystemSpawnSectionEndBehavior {
    #[default]
    SetSystemInactive,
    Deactivate,
    None,
}

/// Sequencer evaluation timing mode matching `EMovieSceneEvaluationType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EMovieSceneEvaluationType {
    #[default]
    FrameLocked,
    WithSubFrames,
}

/// Reset mode invoked on the controller by track tokens matching `FNiagaraSystemInstance::EResetMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EMovieSceneNiagaraResetMode {
    ResetSystem,
    ResetAll,
}

/// Sequencer-animated Niagara component state matching `UNiagaraComponent` fields touched by the track template.
#[derive(Clone, Debug, PartialEq)]
pub struct FMovieSceneNiagaraComponentState {
    pub is_active: bool,
    pub force_solo: bool,
    pub rendering_enabled: bool,
    pub has_controller: bool,
    pub controller_complete: bool,
    pub requested_execution_state: Option<ENiagaraExecutionState>,
    pub age_update_mode: ENiagaraAgeUpdateMode,
    pub allow_scalability: bool,
    pub seek_delta: f32,
    pub desired_age: f32,
    pub lock_desired_age_delta_time_to_seek_delta: bool,
    pub last_reset: Option<EMovieSceneNiagaraResetMode>,
    pub deactivate_immediate_count: u32,
}

impl Default for FMovieSceneNiagaraComponentState {
    /// Construct a default active component with controller attached.
    fn default() -> Self {
        Self {
            is_active: false,
            force_solo: false,
            rendering_enabled: true,
            has_controller: true,
            controller_complete: false,
            requested_execution_state: Some(ENiagaraExecutionState::Active),
            age_update_mode: ENiagaraAgeUpdateMode::TickDeltaTime,
            allow_scalability: true,
            seek_delta: 1.0 / 30.0,
            desired_age: 0.0,
            lock_desired_age_delta_time_to_seek_delta: false,
            last_reset: None,
            deactivate_immediate_count: 0,
        }
    }
}

/// Pre-animated state capture token matching `FPreAnimatedNiagaraComponentToken`.
#[derive(Clone, Debug, PartialEq)]
pub struct FPreAnimatedNiagaraComponentToken {
    pub component_is_active: bool,
    pub component_force_solo: bool,
    pub component_rendering_enabled: bool,
    pub system_instance_execution_state: Option<ENiagaraExecutionState>,
    pub component_age_update_mode: ENiagaraAgeUpdateMode,
    pub component_allow_scalability: bool,
    pub component_seek_delta: f32,
    pub component_desired_age: f32,
    pub component_lock_desired_age_delta_time_to_seek_delta: bool,
}

impl FPreAnimatedNiagaraComponentToken {
    /// Snapshot existing component state matching `FPreAnimatedNiagaraComponentTokenProducer::CacheExistingState`.
    pub fn cache_existing_state(comp: &FMovieSceneNiagaraComponentState) -> Self {
        Self {
            component_is_active: comp.is_active,
            component_force_solo: comp.force_solo,
            component_rendering_enabled: comp.rendering_enabled,
            system_instance_execution_state: if comp.has_controller {
                comp.requested_execution_state
            } else {
                None
            },
            component_age_update_mode: comp.age_update_mode,
            component_allow_scalability: comp.allow_scalability,
            component_seek_delta: comp.seek_delta,
            component_desired_age: comp.desired_age,
            component_lock_desired_age_delta_time_to_seek_delta: comp
                .lock_desired_age_delta_time_to_seek_delta,
        }
    }

    /// Restore cached component state matching `FPreAnimatedNiagaraComponentToken::RestoreState`.
    pub fn restore_state(&self, comp: &mut FMovieSceneNiagaraComponentState) {
        if self.component_is_active {
            comp.is_active = true;
        } else {
            if comp.has_controller {
                comp.last_reset = Some(EMovieSceneNiagaraResetMode::ResetSystem);
            }
            comp.is_active = false;
        }
        comp.force_solo = self.component_force_solo;
        comp.rendering_enabled = self.component_rendering_enabled;
        comp.age_update_mode = self.component_age_update_mode;
        comp.allow_scalability = self.component_allow_scalability;
        comp.seek_delta = self.component_seek_delta;
        comp.desired_age = self.component_desired_age;
        comp.lock_desired_age_delta_time_to_seek_delta =
            self.component_lock_desired_age_delta_time_to_seek_delta;
        if let Some(exec_state) = self.system_instance_execution_state
            && comp.has_controller
        {
            comp.requested_execution_state = Some(exec_state);
        }
    }
}

/// Sequencer evaluation context subset used by `FNiagaraSystemUpdateDesiredAgeExecutionToken`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FMovieSceneNiagaraEvalContext {
    pub current_frame: i32,
    pub range_start_frame: i32,
    pub range_end_frame: i32,
    pub frame_rate_num: u32,
    pub frame_rate_den: u32,
    pub display_rate_num: u32,
    pub display_rate_den: u32,
    pub evaluation_type: EMovieSceneEvaluationType,
    pub is_pre_roll: bool,
}

impl FMovieSceneNiagaraEvalContext {
    /// Convert frame delta to seconds matching `FFrameRate::AsSeconds`.
    pub fn frames_to_seconds(&self, delta_frames: i32) -> f32 {
        if self.frame_rate_num == 0 {
            return 0.0;
        }
        (delta_frames as f64 * f64::from(self.frame_rate_den) / f64::from(self.frame_rate_num))
            as f32
    }

    /// Return true when `[range_start_frame, range_end_frame]` contains `frame`.
    pub fn range_overlaps(&self, frame: i32) -> bool {
        frame >= self.range_start_frame && frame <= self.range_end_frame
    }
}

/// Execution token driving desired age and lifecycle matching `FNiagaraSystemUpdateDesiredAgeExecutionToken`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraSystemUpdateDesiredAgeExecutionToken {
    pub spawn_section_start_frame: i32,
    pub spawn_section_end_frame: i32,
    pub spawn_section_start_behavior: ENiagaraSystemSpawnSectionStartBehavior,
    pub spawn_section_evaluate_behavior: ENiagaraSystemSpawnSectionEvaluateBehavior,
    pub spawn_section_end_behavior: ENiagaraSystemSpawnSectionEndBehavior,
    pub age_update_mode: ENiagaraAgeUpdateMode,
    pub allow_scalability: bool,
}

impl FNiagaraSystemUpdateDesiredAgeExecutionToken {
    /// Apply Sequencer frame evaluation to a bound Niagara component matching `Execute`.
    pub fn execute(
        &self,
        ctx: &FMovieSceneNiagaraEvalContext,
        comp: &mut FMovieSceneNiagaraComponentState,
    ) -> FPreAnimatedNiagaraComponentToken {
        let pre_animated = FPreAnimatedNiagaraComponentToken::cache_existing_state(comp);

        comp.force_solo = true;
        comp.age_update_mode = self.age_update_mode;
        comp.allow_scalability = self.allow_scalability;
        if ctx.display_rate_num > 0 {
            comp.seek_delta = ctx.display_rate_den as f32 / ctx.display_rate_num as f32;
        }
        comp.lock_desired_age_delta_time_to_seek_delta =
            ctx.evaluation_type == EMovieSceneEvaluationType::FrameLocked;

        if ctx.current_frame < self.spawn_section_start_frame {
            if self.spawn_section_start_behavior
                == ENiagaraSystemSpawnSectionStartBehavior::Activate
                && comp.is_active
            {
                comp.is_active = false;
                comp.deactivate_immediate_count += 1;
                if comp.has_controller {
                    comp.last_reset = Some(EMovieSceneNiagaraResetMode::ResetAll);
                }
            }
        } else if ctx.range_overlaps(self.spawn_section_start_frame) {
            if self.spawn_section_start_behavior
                == ENiagaraSystemSpawnSectionStartBehavior::Activate
            {
                if comp.is_active {
                    comp.is_active = false;
                    comp.deactivate_immediate_count += 1;
                    if comp.has_controller {
                        comp.last_reset = Some(EMovieSceneNiagaraResetMode::ResetAll);
                    }
                }
                comp.is_active = true;
                comp.has_controller = true;
            }
        } else if ctx.current_frame < self.spawn_section_end_frame {
            if self.spawn_section_evaluate_behavior
                == ENiagaraSystemSpawnSectionEvaluateBehavior::ActivateIfInactive
            {
                if !comp.is_active {
                    comp.is_active = true;
                    comp.has_controller = true;
                }
                if comp.has_controller {
                    comp.requested_execution_state = Some(ENiagaraExecutionState::Active);
                }
            }
        } else {
            match self.spawn_section_end_behavior {
                ENiagaraSystemSpawnSectionEndBehavior::SetSystemInactive => {
                    if comp.has_controller {
                        comp.requested_execution_state = Some(ENiagaraExecutionState::Inactive);
                    }
                }
                ENiagaraSystemSpawnSectionEndBehavior::Deactivate => {
                    if comp.is_active {
                        comp.is_active = false;
                        comp.deactivate_immediate_count += 1;
                        if comp.has_controller {
                            comp.last_reset = Some(EMovieSceneNiagaraResetMode::ResetAll);
                        }
                    }
                }
                ENiagaraSystemSpawnSectionEndBehavior::None => {}
            }
        }

        comp.rendering_enabled = !ctx.is_pre_roll;
        if comp.has_controller && !comp.controller_complete {
            let raw_sec = ctx.frames_to_seconds(ctx.current_frame - self.spawn_section_start_frame);
            let desired_age = (raw_sec * MIN_AGE_RESOLUTION).round() / MIN_AGE_RESOLUTION;
            if desired_age >= 0.0 {
                let frame_offset = if comp.lock_desired_age_delta_time_to_seek_delta {
                    comp.seek_delta / 4.0
                } else {
                    0.0
                };
                comp.desired_age = desired_age + frame_offset;
            }
        }

        pre_animated
    }
}

/// MovieScene track implementation matching `FMovieSceneNiagaraSystemTrackImplementation`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FMovieSceneNiagaraSystemTrackImplementation {
    pub spawn_section_start_frame: i32,
    pub spawn_section_end_frame: i32,
    pub spawn_section_start_behavior: ENiagaraSystemSpawnSectionStartBehavior,
    pub spawn_section_evaluate_behavior: ENiagaraSystemSpawnSectionEvaluateBehavior,
    pub spawn_section_end_behavior: ENiagaraSystemSpawnSectionEndBehavior,
    pub age_update_mode: ENiagaraAgeUpdateMode,
    pub allow_scalability: bool,
}

impl FMovieSceneNiagaraSystemTrackImplementation {
    /// Emit an execution token unless a shared SimCache marker already owns `object_binding_id` (`Evaluate`).
    pub fn evaluate(
        &self,
        object_binding_id: u64,
        shared_cache_bound_objects: &[u64],
    ) -> Option<FNiagaraSystemUpdateDesiredAgeExecutionToken> {
        if shared_cache_bound_objects.contains(&object_binding_id) {
            return None;
        }
        Some(FNiagaraSystemUpdateDesiredAgeExecutionToken {
            spawn_section_start_frame: self.spawn_section_start_frame,
            spawn_section_end_frame: self.spawn_section_end_frame,
            spawn_section_start_behavior: self.spawn_section_start_behavior,
            spawn_section_evaluate_behavior: self.spawn_section_evaluate_behavior,
            spawn_section_end_behavior: self.spawn_section_end_behavior,
            age_update_mode: self.age_update_mode,
            allow_scalability: self.allow_scalability,
        })
    }
}
