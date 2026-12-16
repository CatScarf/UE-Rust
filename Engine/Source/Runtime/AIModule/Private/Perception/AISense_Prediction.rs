use crate::ai_perception_types::{
    FAISenseID, FAIStimulus, FPerceptionListener, FPerceptionListenerID, FPerceptionTarget,
};
use crate::ai_sense::UAISense;
use crate::ai_types::FGenericTeamId;
use std::collections::HashMap;
use ue_core::transform::FVector;

/// Target position prediction request matching UE 6 FAIPredictionEvent.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FAIPredictionEvent {
    pub requestor_id: u64,
    pub predicted_actor_id: u64,
    pub predicted_actor_location: FVector,
    pub predicted_actor_velocity: FVector,
    pub time_to_predict: f32,
}

/// Prediction sense implementation matching UE 6 UAISense_Prediction.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UAISense_Prediction {
    pub base: UAISense,
    pub registered_events: Vec<FAIPredictionEvent>,
}

impl Default for UAISense_Prediction {
    /// Initialize prediction sense.
    fn default() -> Self {
        Self {
            base: UAISense {
                sense_id: FAISenseID::PREDICTION,
                ..UAISense::default()
            },
            registered_events: Vec::new(),
        }
    }
}

impl UAISense_Prediction {
    /// Enqueue a linear velocity prediction request.
    pub fn register_event(&mut self, event: FAIPredictionEvent) {
        self.registered_events.push(event);
        self.base.request_immediate_update();
    }

    /// Evaluate linear target extrapolation `Loc + Vel * TimeToPredict` for requestors.
    pub fn update(
        &mut self,
        listeners: &HashMap<FPerceptionListenerID, FPerceptionListener>,
    ) -> Vec<(FPerceptionListenerID, FPerceptionTarget, FAIStimulus)> {
        let mut out = Vec::new();
        for event in self.registered_events.drain(..) {
            let t = event.time_to_predict as f64;
            let predicted = [
                event.predicted_actor_location[0] + event.predicted_actor_velocity[0] * t,
                event.predicted_actor_location[1] + event.predicted_actor_velocity[1] * t,
                event.predicted_actor_location[2] + event.predicted_actor_velocity[2] * t,
            ];
            for (listener_id, listener) in listeners {
                if listener.owner_actor_id == event.requestor_id
                    && listener.has_sense(FAISenseID::PREDICTION)
                {
                    let stim = FAIStimulus::new(
                        FAISenseID::PREDICTION,
                        1.0,
                        predicted,
                        listener.cached_location,
                        true,
                        f32::MAX,
                    );
                    let target = FPerceptionTarget::make_actor(
                        event.predicted_actor_id,
                        predicted,
                        FGenericTeamId::NO_TEAM,
                    );
                    out.push((*listener_id, target, stim));
                }
            }
        }
        self.base.time_until_next_update = UAISense::SUSPEND_NEXT_UPDATE;
        out
    }
}
