use crate::ai_perception_component::UAIPerceptionComponent;
use crate::ai_perception_spatial_registry::UAIPerceptionSpatialRegistry;
use crate::ai_perception_types::{
    FAISenseID, FAIStimulus, FPerceptionListener, FPerceptionListenerID, FPerceptionTarget,
};
use crate::ai_sense_damage::{FAIDamageEvent, UAISense_Damage};
use crate::ai_sense_hearing::{FAINoiseEvent, UAISense_Hearing};
use crate::ai_sense_prediction::{FAIPredictionEvent, UAISense_Prediction};
use crate::ai_sense_sight::UAISense_Sight;
use crate::ai_sense_team::{FAITeamStimulusEvent, UAISense_Team};
use crate::ai_sense_touch::{FAITouchEvent, UAISense_Touch};
use std::collections::HashMap;
use ue_core::transform::FVector;

/// World-level AI perception coordinator matching UE 6 UAIPerceptionSystem.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UAIPerceptionSystem {
    pub next_listener_id: u32,
    pub perception_aging_rate: f32,
    pub current_time: f64,
    pub listeners: HashMap<FPerceptionListenerID, FPerceptionListener>,
    pub sight: UAISense_Sight,
    pub hearing: UAISense_Hearing,
    pub damage: UAISense_Damage,
    pub touch: UAISense_Touch,
    pub team: UAISense_Team,
    pub prediction: UAISense_Prediction,
    pub spatial_registry: UAIPerceptionSpatialRegistry,
    pub pending_stimuli: Vec<(FPerceptionListenerID, FPerceptionTarget, FAIStimulus)>,
}

impl UAIPerceptionSystem {
    /// Create a perception system with UE 6 default 0.3s aging rate.
    pub fn new() -> Self {
        Self {
            next_listener_id: 1,
            perception_aging_rate: 0.3,
            ..Self::default()
        }
    }

    /// Register a new listener and return its assigned FPerceptionListenerID.
    pub fn register_listener(
        &mut self,
        mut listener: FPerceptionListener,
    ) -> FPerceptionListenerID {
        let id = FPerceptionListenerID(self.next_listener_id.max(1));
        self.next_listener_id = id.0.saturating_add(1);
        listener.listener_id = id;
        self.listeners.insert(id, listener);
        id
    }

    /// Unregister a listener by ID.
    pub fn unregister_listener(&mut self, listener_id: FPerceptionListenerID) {
        self.listeners.remove(&listener_id);
        self.sight.digested_properties.remove(&listener_id);
        self.hearing.digested_properties.remove(&listener_id);
    }

    /// Report a noise event into the hearing sense.
    pub fn report_noise(&mut self, event: FAINoiseEvent) {
        self.hearing.report_noise_event(event);
    }

    /// Report a damage event into the damage sense.
    pub fn report_damage(&mut self, event: FAIDamageEvent) {
        self.damage.register_event(event);
    }

    /// Report a touch event into the touch sense.
    pub fn report_touch(&mut self, event: FAITouchEvent) {
        self.touch.register_event(event);
    }

    /// Report a team broadcast event into the team sense.
    pub fn report_team(&mut self, event: FAITeamStimulusEvent) {
        self.team.register_event(event);
    }

    /// Report a prediction request into the prediction sense.
    pub fn report_prediction(&mut self, event: FAIPredictionEvent) {
        self.prediction.register_event(event);
    }

    /// Tick all senses and deliver generated stimuli into registered perception components.
    pub fn tick<F>(
        &mut self,
        delta_seconds: f32,
        components: &mut HashMap<FPerceptionListenerID, UAIPerceptionComponent>,
        line_of_sight: F,
    ) -> usize
    where
        F: FnMut(FVector, FVector) -> bool,
    {
        self.current_time += delta_seconds as f64;
        self.spatial_registry.sweep(delta_seconds);

        let mut stimuli = Vec::new();
        if self.sight.base.tick_progress(delta_seconds) || !self.sight.queries_list.is_empty() {
            stimuli.extend(self.sight.update(&self.listeners, line_of_sight));
        }
        if !self.hearing.noise_events.is_empty() {
            stimuli.extend(self.hearing.update(&self.listeners));
        }
        if !self.damage.registered_events.is_empty() {
            stimuli.extend(self.damage.update(&self.listeners));
        }
        if !self.touch.registered_events.is_empty() {
            stimuli.extend(self.touch.update(&self.listeners));
        }
        if !self.team.registered_events.is_empty() {
            stimuli.extend(self.team.update(&self.listeners));
        }
        if !self.prediction.registered_events.is_empty() {
            stimuli.extend(self.prediction.update(&self.listeners));
        }

        let delivered = stimuli.len();
        for (listener_id, target, stim) in stimuli {
            if let Some(comp) = components.get_mut(&listener_id) {
                comp.register_stimulus(target, stim);
            } else {
                self.pending_stimuli.push((listener_id, target, stim));
            }
        }
        for comp in components.values_mut() {
            comp.age_stimuli(delta_seconds);
        }
        delivered
    }

    /// Return the default sense ID for a named sense channel.
    pub fn find_sense_id_by_name(name: &str) -> FAISenseID {
        match name {
            "Sight" | "AISense_Sight" => FAISenseID::SIGHT,
            "Hearing" | "AISense_Hearing" => FAISenseID::HEARING,
            "Damage" | "AISense_Damage" => FAISenseID::DAMAGE,
            "Touch" | "AISense_Touch" => FAISenseID::TOUCH,
            "Team" | "AISense_Team" => FAISenseID::TEAM,
            "Prediction" | "AISense_Prediction" => FAISenseID::PREDICTION,
            "Blueprint" | "AISense_Blueprint" => FAISenseID::BLUEPRINT,
            _ => FAISenseID::INVALID,
        }
    }
}
