use crate::ai_perception_types::{
    FAISenseID, FAIStimulus, FPerceptionListener, FPerceptionListenerID, FPerceptionTarget,
};
use crate::ai_sense::UAISense;
use crate::ai_types::FGenericTeamId;
use std::collections::HashMap;
use ue_core::transform::FVector;

/// Damage perception event matching UE 6 FAIDamageEvent.
#[derive(Debug, Clone, PartialEq)]
pub struct FAIDamageEvent {
    pub amount: f32,
    pub location: FVector,
    pub hit_location: FVector,
    pub damaged_actor_id: u64,
    pub instigator_id: u64,
    pub tag: String,
}

impl Default for FAIDamageEvent {
    /// Initialize damage event with unit damage amount.
    fn default() -> Self {
        Self {
            amount: 1.0,
            location: [0.0; 3],
            hit_location: [0.0; 3],
            damaged_actor_id: 0,
            instigator_id: 0,
            tag: String::new(),
        }
    }
}

/// Damage sense implementation matching UE 6 UAISense_Damage.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UAISense_Damage {
    pub base: UAISense,
    pub registered_events: Vec<FAIDamageEvent>,
}

impl Default for UAISense_Damage {
    /// Initialize damage sense.
    fn default() -> Self {
        Self {
            base: UAISense {
                sense_id: FAISenseID::DAMAGE,
                ..UAISense::default()
            },
            registered_events: Vec::new(),
        }
    }
}

impl UAISense_Damage {
    /// Register a damage event and schedule an immediate sense update.
    pub fn register_event(&mut self, event: FAIDamageEvent) {
        if event.damaged_actor_id != 0 {
            self.registered_events.push(event);
            self.base.request_immediate_update();
        }
    }

    /// Dispatch queued damage events to listeners owning the damaged actors.
    pub fn update(
        &mut self,
        listeners: &HashMap<FPerceptionListenerID, FPerceptionListener>,
    ) -> Vec<(FPerceptionListenerID, FPerceptionTarget, FAIStimulus)> {
        let mut out = Vec::new();
        for event in self.registered_events.drain(..) {
            for (listener_id, listener) in listeners {
                if listener.owner_actor_id == event.damaged_actor_id
                    && listener.has_sense(FAISenseID::DAMAGE)
                {
                    let mut stim = FAIStimulus::new(
                        FAISenseID::DAMAGE,
                        event.amount,
                        event.location,
                        event.hit_location,
                        true,
                        f32::MAX,
                    );
                    stim.tag = event.tag.clone();
                    let instigator = if event.instigator_id != 0 {
                        event.instigator_id
                    } else {
                        event.damaged_actor_id
                    };
                    let target = FPerceptionTarget::make_actor(
                        instigator,
                        event.location,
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
