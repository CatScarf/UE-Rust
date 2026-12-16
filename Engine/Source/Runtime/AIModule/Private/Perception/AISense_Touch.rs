use crate::ai_perception_types::{
    FAISenseID, FAIStimulus, FPerceptionListener, FPerceptionListenerID, FPerceptionTarget,
};
use crate::ai_sense::UAISense;
use crate::ai_types::FGenericTeamId;
use std::collections::HashMap;
use ue_core::transform::FVector;

/// Touch perception event matching UE 6 FAITouchEvent.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FAITouchEvent {
    pub location: FVector,
    pub touch_receiver_id: u64,
    pub other_actor_id: u64,
}

/// Touch sense implementation matching UE 6 UAISense_Touch.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UAISense_Touch {
    pub base: UAISense,
    pub registered_events: Vec<FAITouchEvent>,
}

impl Default for UAISense_Touch {
    /// Initialize touch sense.
    fn default() -> Self {
        Self {
            base: UAISense {
                sense_id: FAISenseID::TOUCH,
                ..UAISense::default()
            },
            registered_events: Vec::new(),
        }
    }
}

impl UAISense_Touch {
    /// Register a touch event and schedule an immediate sense update.
    pub fn register_event(&mut self, event: FAITouchEvent) {
        self.registered_events.push(event);
        self.base.request_immediate_update();
    }

    /// Dispatch queued touch events to listeners matching `touch_receiver_id`.
    pub fn update(
        &mut self,
        listeners: &HashMap<FPerceptionListenerID, FPerceptionListener>,
    ) -> Vec<(FPerceptionListenerID, FPerceptionTarget, FAIStimulus)> {
        let mut out = Vec::new();
        for event in self.registered_events.drain(..) {
            for (listener_id, listener) in listeners {
                if listener.owner_actor_id == event.touch_receiver_id
                    && listener.has_sense(FAISenseID::TOUCH)
                {
                    let stim = FAIStimulus::new(
                        FAISenseID::TOUCH,
                        1.0,
                        event.location,
                        listener.cached_location,
                        true,
                        f32::MAX,
                    );
                    let target = FPerceptionTarget::make_actor(
                        event.other_actor_id,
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
