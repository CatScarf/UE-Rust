use crate::ai_perception_types::{FAISenseID, FPerceptionListenerID};
use crate::ai_sense::UAISense;
use crate::ai_sense_event::UAISenseEvent;

/// Blueprint-extensible AI sense matching UE 6 UAISense_Blueprint.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UAISense_Blueprint {
    pub base: UAISense,
    pub listener_container: Vec<FPerceptionListenerID>,
    pub unprocessed_events: Vec<UAISenseEvent>,
}

impl Default for UAISense_Blueprint {
    /// Initialize blueprint sense with empty listener and event buffers.
    fn default() -> Self {
        Self {
            base: UAISense {
                sense_id: FAISenseID::BLUEPRINT,
                ..UAISense::default()
            },
            listener_container: Vec::new(),
            unprocessed_events: Vec::new(),
        }
    }
}

impl UAISense_Blueprint {
    /// Register a listener with this blueprint sense.
    pub fn on_new_listener(&mut self, listener_id: FPerceptionListenerID) {
        if !self.listener_container.contains(&listener_id) {
            self.listener_container.push(listener_id);
        }
    }

    /// Remove a listener from this blueprint sense.
    pub fn on_listener_removed(&mut self, listener_id: FPerceptionListenerID) {
        self.listener_container.retain(|&id| id != listener_id);
    }

    /// Queue a custom event for blueprint processing.
    pub fn register_event(&mut self, event: UAISenseEvent) {
        self.unprocessed_events.push(event);
        self.base.request_immediate_update();
    }
}
