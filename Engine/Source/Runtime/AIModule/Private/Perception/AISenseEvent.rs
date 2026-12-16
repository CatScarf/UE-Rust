use crate::ai_perception_types::FAISenseID;
use ue_core::transform::FVector;

/// Abstract sense event wrapper matching UE 6 UAISenseEvent variants.
#[derive(Debug, Clone, PartialEq)]
pub enum UAISenseEvent {
    Hearing {
        noise_location: FVector,
        loudness: f32,
        max_range: f32,
        instigator_id: u64,
        tag: String,
    },
    Damage {
        damaged_actor_id: u64,
        instigator_id: u64,
        amount: f32,
        event_location: FVector,
        hit_location: FVector,
        tag: String,
    },
    Team {
        broadcaster_id: u64,
        enemy_id: u64,
        last_location: FVector,
        range: f32,
        information_age: f32,
        strength: f32,
    },
}

impl UAISenseEvent {
    /// Return the FAISenseID corresponding to this sense event.
    pub fn get_sense_id(&self) -> FAISenseID {
        match self {
            Self::Hearing { .. } => FAISenseID::HEARING,
            Self::Damage { .. } => FAISenseID::DAMAGE,
            Self::Team { .. } => FAISenseID::TEAM,
        }
    }
}
