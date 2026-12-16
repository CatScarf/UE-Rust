use crate::movie_scene_control_rig_component_types::{
    FBaseControlRigEvalData, FControlRigComponentTypes,
};
use crate::movie_scene_control_rig_parameter_buffer::{
    EControlRigParameterBufferIndexStability, FControlRigParameterValues,
};
use std::collections::BTreeMap;

/// Per-parameter blend tracking info matching UE 6 FAnimatedControlRigParameterInfo.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FAnimatedControlRigParameterInfo {
    pub num_contributors: i32,
    pub output_entity_id: u32,
    pub blend_channel_id: u16,
}

/// Pre-animated transient/persistent buffer pair matching UE 6 FPreAnimatedBufferPairs.
#[derive(Debug, Clone)]
pub struct FPreAnimatedBufferPairs {
    pub transient: FControlRigParameterValues,
    pub persistent: FControlRigParameterValues,
}

impl Default for FPreAnimatedBufferPairs {
    /// Construct unstable-indexed transient and persistent restore buffers.
    fn default() -> Self {
        Self {
            transient: FControlRigParameterValues::new(
                EControlRigParameterBufferIndexStability::Unstable,
            ),
            persistent: FControlRigParameterValues::new(
                EControlRigParameterBufferIndexStability::Unstable,
            ),
        }
    }
}

/// Saved skeletal mesh animation mode prior to Sequencer binding matching UE 6 FPreAnimatedControlRigState.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FPreAnimatedControlRigState {
    pub saved_animation_mode: u8,
    pub anim_mixer_pose_producer: bool,
}

/// Entity system tracking and accumulating ControlRig Sequencer parameters matching UE 6 UMovieSceneControlRigSystem.
#[derive(Debug, Default, Clone)]
pub struct UMovieSceneControlRigSystem {
    pub component_types: FControlRigComponentTypes,
    pub active_evaluations: BTreeMap<String, FBaseControlRigEvalData>,
    pub parameter_infos: BTreeMap<String, FAnimatedControlRigParameterInfo>,
    pub pre_animated_rig_states: BTreeMap<String, FPreAnimatedControlRigState>,
    pub pre_animated_parameters: BTreeMap<String, FPreAnimatedBufferPairs>,
    pub accumulated_buffers: BTreeMap<String, FControlRigParameterValues>,
}

impl UMovieSceneControlRigSystem {
    /// Register or update a base ControlRig evaluation entry.
    pub fn register_evaluation(
        &mut self,
        rig_name: impl Into<String>,
        eval: FBaseControlRigEvalData,
    ) {
        let name = rig_name.into();
        self.active_evaluations.insert(name.clone(), eval);
        self.accumulated_buffers.entry(name).or_default();
    }

    /// Cache pre-animated state for `rig_name` if not already captured.
    pub fn cache_pre_animated_state(
        &mut self,
        rig_name: &str,
        animation_mode: u8,
        anim_mixer_pose_producer: bool,
    ) {
        self.pre_animated_rig_states
            .entry(rig_name.to_string())
            .or_insert(FPreAnimatedControlRigState {
                saved_animation_mode: animation_mode,
                anim_mixer_pose_producer,
            });
    }

    /// Restore and remove cached pre-animated state for `rig_name`.
    pub fn restore_pre_animated_state(
        &mut self,
        rig_name: &str,
    ) -> Option<FPreAnimatedControlRigState> {
        self.pre_animated_parameters.remove(rig_name);
        self.pre_animated_rig_states.remove(rig_name)
    }

    /// Reset all accumulated per-frame parameter buffers prior to a new evaluation pass.
    pub fn reset_accumulated_buffers(&mut self) {
        for buf in self.accumulated_buffers.values_mut() {
            buf.reset();
        }
    }

    /// Remove stale parameter info entries whose contributor count dropped to zero.
    pub fn collect_garbage(&mut self) -> usize {
        let before = self.parameter_infos.len();
        self.parameter_infos
            .retain(|_, info| info.num_contributors > 0);
        before - self.parameter_infos.len()
    }
}
