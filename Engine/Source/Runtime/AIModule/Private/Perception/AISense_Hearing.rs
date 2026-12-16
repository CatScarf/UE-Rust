use crate::ai_perception_types;
use crate::ai_sense::UAISense;
use std::collections::HashMap;
use ue_core::transform::FVector;

/// Noise stimulus event matching UE 6 FAINoiseEvent.
#[derive(Debug, Clone, PartialEq)]
pub struct FAINoiseEvent {
    pub age: f32,
    pub noise_location: FVector,
    pub loudness: f32,
    pub max_range: f32,
    pub instigator_id: u64,
    pub instigator_team: crate::ai_types::FGenericTeamId,
    pub tag: String,
}

impl Default for FAINoiseEvent {
    /// Initialize a default noise event with unit loudness.
    fn default() -> Self {
        Self {
            age: 0.0,
            noise_location: [0.0; 3],
            loudness: 1.0,
            max_range: 0.0,
            instigator_id: 0,
            instigator_team: crate::ai_types::FGenericTeamId::NO_TEAM,
            tag: String::new(),
        }
    }
}

/// Per-listener digested hearing config matching UE 6 FDigestedHearingProperties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FDigestedHearingProperties {
    pub hearing_range_sq: f32,
    pub affiliation_flags: ai_perception_types::FAISenseAffiliationFilter,
}

impl Default for FDigestedHearingProperties {
    /// Default hearing range is 3000 cm.
    fn default() -> Self {
        Self {
            hearing_range_sq: 3000.0 * 3000.0,
            affiliation_flags: ai_perception_types::FAISenseAffiliationFilter::default(),
        }
    }
}

/// Hearing sense implementation matching UE 6 UAISense_Hearing.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UAISense_Hearing {
    pub base: UAISense,
    pub noise_events: Vec<FAINoiseEvent>,
    pub speed_of_sound_sq: f32,
    pub digested_properties:
        HashMap<ai_perception_types::FPerceptionListenerID, FDigestedHearingProperties>,
}

impl Default for UAISense_Hearing {
    /// Initialize hearing sense with zero speed-of-sound delay (instant propagation).
    fn default() -> Self {
        Self {
            base: UAISense {
                sense_id: ai_perception_types::FAISenseID::HEARING,
                ..UAISense::default()
            },
            noise_events: Vec::new(),
            speed_of_sound_sq: 0.0,
            digested_properties: HashMap::new(),
        }
    }
}

impl UAISense_Hearing {
    /// Enqueue a noise event for processing on the next perception update.
    pub fn report_noise_event(&mut self, event: FAINoiseEvent) {
        self.noise_events.push(event);
        self.base.request_immediate_update();
    }

    /// Process queued noise events against listeners and emit matching hearing stimuli.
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
        let events = std::mem::take(&mut self.noise_events);
        for event in events {
            let max_range_sq = event.max_range * event.max_range;
            for (listener_id, listener) in listeners {
                let Some(props) = self.digested_properties.get(listener_id) else {
                    continue;
                };
                if !props
                    .affiliation_flags
                    .should_sense_team(listener.team_id, event.instigator_team)
                {
                    continue;
                }
                let dist_sq =
                    ai_perception_types::dist_sq_3d(listener.cached_location, event.noise_location);
                let loudness_range_sq = props.hearing_range_sq * event.loudness * event.loudness;
                if dist_sq > loudness_range_sq {
                    continue;
                }
                if event.max_range > 0.0 && dist_sq > max_range_sq {
                    continue;
                }
                let mut stim = ai_perception_types::FAIStimulus::new(
                    ai_perception_types::FAISenseID::HEARING,
                    event.loudness,
                    event.noise_location,
                    listener.cached_location,
                    true,
                    f32::MAX,
                );
                stim.tag = event.tag.clone();
                let target = ai_perception_types::FPerceptionTarget::make_actor(
                    event.instigator_id,
                    event.noise_location,
                    event.instigator_team,
                );
                out.push((*listener_id, target, stim));
            }
        }
        self.base.time_until_next_update = UAISense::SUSPEND_NEXT_UPDATE;
        out
    }
}
