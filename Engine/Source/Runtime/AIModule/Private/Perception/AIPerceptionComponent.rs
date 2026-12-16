use crate::ai_perception_types::{
    FAISenseID, FAIStimulus, FPerceptionListenerID, FPerceptionTarget, FPerceptionTargetId,
};
use crate::ai_sense::UAISenseConfig;
use std::collections::HashMap;
use ue_core::transform::FVector;

/// Per-target perception memory record matching UE 6 FActorPerceptionInfo.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FActorPerceptionInfo {
    pub target: FPerceptionTarget,
    pub last_sensed_stimuli: HashMap<FAISenseID, FAIStimulus>,
    pub is_hostile: bool,
    pub is_friendly: bool,
}

impl FActorPerceptionInfo {
    /// Return true when any stored stimulus for this target is currently active.
    pub fn has_any_current_stimulus(&self) -> bool {
        self.last_sensed_stimuli
            .values()
            .any(FAIStimulus::is_active)
    }

    /// Return true when any stimulus (active or expired) has ever been recorded.
    pub fn has_any_known_stimulus(&self) -> bool {
        !self.last_sensed_stimuli.is_empty()
    }

    /// Return the freshest active stimulus location, if any.
    pub fn get_last_stimulus_location(&self) -> Option<FVector> {
        self.last_sensed_stimuli
            .values()
            .filter(|s| s.is_active())
            .min_by(|a, b| a.age.total_cmp(&b.age))
            .map(|s| s.stimulus_location)
    }
}

/// Listener perception component matching UE 6 UAIPerceptionComponent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UAIPerceptionComponent {
    pub listener_id: FPerceptionListenerID,
    pub owner_actor_id: u64,
    pub dominant_sense: FAISenseID,
    pub senses_config: Vec<UAISenseConfig>,
    pub perceptual_data: HashMap<FPerceptionTargetId, FActorPerceptionInfo>,
    pub forget_stale_actors: bool,
}

impl UAIPerceptionComponent {
    /// Configure a sense on this component and set dominant sense if unset.
    pub fn configure_sense(&mut self, config: UAISenseConfig) {
        let sense_id = config.sense_id;
        if let Some(existing) = self
            .senses_config
            .iter_mut()
            .find(|c| c.sense_id == sense_id)
        {
            *existing = config;
        } else {
            self.senses_config.push(config);
        }
        if !self.dominant_sense.is_valid() {
            self.dominant_sense = sense_id;
        }
    }

    /// Record an incoming stimulus for `target` and return true when state changed.
    pub fn register_stimulus(&mut self, target: FPerceptionTarget, stimulus: FAIStimulus) -> bool {
        let entry = self
            .perceptual_data
            .entry(target.id)
            .or_insert_with(|| FActorPerceptionInfo {
                target,
                ..FActorPerceptionInfo::default()
            });
        entry.target = target;
        let prev_active = entry
            .last_sensed_stimuli
            .get(&stimulus.sense_id)
            .map(FAIStimulus::is_active)
            .unwrap_or(false);
        let next_active = stimulus.is_active();
        entry
            .last_sensed_stimuli
            .insert(stimulus.sense_id, stimulus);
        prev_active != next_active || next_active
    }

    /// Age all stored stimuli by `delta_seconds` and return forgotten target IDs.
    pub fn age_stimuli(&mut self, delta_seconds: f32) -> Vec<FPerceptionTargetId> {
        let mut forgotten = Vec::new();
        for (&target_id, info) in &mut self.perceptual_data {
            for stim in info.last_sensed_stimuli.values_mut() {
                stim.age_stimulus(delta_seconds);
            }
            if self.forget_stale_actors && !info.has_any_current_stimulus() {
                forgotten.push(target_id);
            }
        }
        for id in &forgotten {
            self.perceptual_data.remove(id);
        }
        forgotten
    }

    /// Return all currently perceived targets (optionally filtered by `sense_id`).
    pub fn get_currently_perceived_targets(
        &self,
        sense_id: Option<FAISenseID>,
    ) -> Vec<FPerceptionTarget> {
        self.perceptual_data
            .values()
            .filter(|info| match sense_id {
                Some(id) => info
                    .last_sensed_stimuli
                    .get(&id)
                    .map(FAIStimulus::is_active)
                    .unwrap_or(false),
                None => info.has_any_current_stimulus(),
            })
            .map(|info| info.target)
            .collect()
    }

    /// Forget all tracked perception entries.
    pub fn forget_all(&mut self) {
        self.perceptual_data.clear();
    }
}
