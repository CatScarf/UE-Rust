use crate::ai_perception_types;
use crate::ai_sense::UAISense;
use crate::ai_types::FGenericTeamId;
use std::collections::HashMap;
use ue_core::transform::FVector;

/// Team stimulus broadcast event matching UE 6 FAITeamStimulusEvent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FAITeamStimulusEvent {
    pub last_location: FVector,
    pub range_sq: f32,
    pub information_age: f32,
    pub strength: f32,
    pub team_identifier: FGenericTeamId,
    pub broadcaster_id: u64,
    pub enemy_id: u64,
}

impl Default for FAITeamStimulusEvent {
    /// Initialize an empty team stimulus event.
    fn default() -> Self {
        Self {
            last_location: [0.0; 3],
            range_sq: 0.0,
            information_age: 0.0,
            strength: 1.0,
            team_identifier: FGenericTeamId::NO_TEAM,
            broadcaster_id: 0,
            enemy_id: 0,
        }
    }
}

/// Team sense implementation matching UE 6 UAISense_Team.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UAISense_Team {
    pub base: UAISense,
    pub registered_events: Vec<FAITeamStimulusEvent>,
}

impl Default for UAISense_Team {
    /// Initialize team sense.
    fn default() -> Self {
        Self {
            base: UAISense {
                sense_id: ai_perception_types::FAISenseID::TEAM,
                ..UAISense::default()
            },
            registered_events: Vec::new(),
        }
    }
}

impl UAISense_Team {
    /// Enqueue a team stimulus broadcast event.
    pub fn register_event(&mut self, event: FAITeamStimulusEvent) {
        self.registered_events.push(event);
        self.base.request_immediate_update();
    }

    /// Broadcast team events to teammates within `range_sq`.
    pub fn update(
        &mut self,
        listeners: &HashMap<
            ai_perception_types::FPerceptionListenerID,
            ai_perception_types::FPerceptionListener,
        >,
    ) -> Vec<(
        ai_perception_types::FPerceptionListenerID,
        ai_perception_types::FPerceptionTarget,
        ai_perception_types::FAIStimulus,
    )> {
        let mut out = Vec::new();
        for event in self.registered_events.drain(..) {
            for (listener_id, listener) in listeners {
                if listener.team_id != event.team_identifier
                    || listener.owner_actor_id == event.broadcaster_id
                    || !listener.has_sense(ai_perception_types::FAISenseID::TEAM)
                {
                    continue;
                }
                let dist_sq =
                    ai_perception_types::dist_sq_3d(listener.cached_location, event.last_location);
                if dist_sq <= event.range_sq {
                    let mut stim = ai_perception_types::FAIStimulus::new(
                        ai_perception_types::FAISenseID::TEAM,
                        event.strength,
                        event.last_location,
                        listener.cached_location,
                        true,
                        f32::MAX,
                    );
                    stim.age = event.information_age;
                    let target = ai_perception_types::FPerceptionTarget::make_actor(
                        event.enemy_id,
                        event.last_location,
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
