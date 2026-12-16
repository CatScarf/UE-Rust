use crate::ai_perception_types::FAISenseID;

/// Auto-registering stimuli source component matching UE 6 UAIPerceptionStimuliSourceComponent.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UAIPerceptionStimuliSourceComponent {
    pub owner_actor_id: u64,
    pub auto_register_as_source: bool,
    pub register_as_source_for_senses: Vec<FAISenseID>,
    pub successfully_registered: bool,
}

impl UAIPerceptionStimuliSourceComponent {
    /// Add a sense channel for stimuli source registration.
    pub fn register_for_sense(&mut self, sense_id: FAISenseID) {
        if sense_id.is_valid() && !self.register_as_source_for_senses.contains(&sense_id) {
            self.register_as_source_for_senses.push(sense_id);
        }
    }

    /// Remove a sense channel from stimuli source registration.
    pub fn unregister_from_sense(&mut self, sense_id: FAISenseID) {
        self.register_as_source_for_senses
            .retain(|&id| id != sense_id);
    }

    /// Unregister from all configured senses.
    pub fn unregister_from_perception_system(&mut self) {
        self.successfully_registered = false;
    }
}
