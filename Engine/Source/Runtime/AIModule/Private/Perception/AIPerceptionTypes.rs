use crate::ai_types::{ETeamAttitude, FGenericTeamId};
use ue_core::transform::FVector;

/// Invalid sense index sentinel matching UE 6 FAISenseID::InvalidID.
pub const INVALID_SENSE_ID: u8 = u8::MAX;

/// Invalid unsigned identifier sentinel matching UE 6 FAISystem::InvalidUnsignedID.
pub const INVALID_PERCEPTION_TARGET_ID: u32 = u32::MAX;

/// Compute squared Euclidean distance between two world points.
pub fn dist_sq_3d(a: FVector, b: FVector) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    (dx * dx + dy * dy + dz * dz) as f32
}

/// Opaque perceived target identifier matching UE 6 FPerceptionTargetId.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FPerceptionTargetId(pub u32);

impl Default for FPerceptionTargetId {
    /// Default target identifier is invalid.
    fn default() -> Self {
        Self::INVALID
    }
}

impl FPerceptionTargetId {
    pub const INVALID: Self = Self(INVALID_PERCEPTION_TARGET_ID);

    /// Return true when this target identifier is valid.
    pub fn is_valid(self) -> bool {
        self.0 != INVALID_PERCEPTION_TARGET_ID
    }
}

/// Opaque sense identifier matching UE 6 FAISenseID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FAISenseID(pub u8);

impl Default for FAISenseID {
    /// Default sense identifier is invalid.
    fn default() -> Self {
        Self::INVALID
    }
}

impl FAISenseID {
    pub const INVALID: Self = Self(INVALID_SENSE_ID);
    pub const SIGHT: Self = Self(0);
    pub const HEARING: Self = Self(1);
    pub const DAMAGE: Self = Self(2);
    pub const TOUCH: Self = Self(3);
    pub const TEAM: Self = Self(4);
    pub const PREDICTION: Self = Self(5);
    pub const BLUEPRINT: Self = Self(6);

    /// Return true when this sense ID is valid.
    pub fn is_valid(self) -> bool {
        self.0 != INVALID_SENSE_ID
    }
}

/// Listener identifier handle matching UE 6 FPerceptionListenerID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FPerceptionListenerID(pub u32);

impl FPerceptionListenerID {
    pub const INVALID: Self = Self(0);

    /// Return true when this listener identifier is non-zero.
    pub fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// Sense-agnostic perceived target snapshot matching UE 6 FPerceptionTarget.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FPerceptionTarget {
    pub id: FPerceptionTargetId,
    pub actor_id: u64,
    pub location: FVector,
    pub team_id: FGenericTeamId,
}

impl FPerceptionTarget {
    /// Create a target wrapping an actor ID, location, and team.
    pub fn make_actor(actor_id: u64, location: FVector, team_id: FGenericTeamId) -> Self {
        Self {
            id: FPerceptionTargetId(actor_id as u32),
            actor_id,
            location,
            team_id,
        }
    }

    /// Return true when this target references a valid entity.
    pub fn is_valid(&self) -> bool {
        self.id.is_valid() && self.actor_id != 0
    }
}

/// Bitmask of enabled sense channels matching UE 6 FPerceptionChannelWhitelist.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FPerceptionChannelWhitelist(pub u32);

impl FPerceptionChannelWhitelist {
    /// Enable the given sense ID in this whitelist mask.
    pub fn accept_channel(&mut self, sense_id: FAISenseID) {
        if sense_id.is_valid() && (sense_id.0 as u32) < 32 {
            self.0 |= 1u32 << sense_id.0;
        }
    }

    /// Disable the given sense ID in this whitelist mask.
    pub fn decline_channel(&mut self, sense_id: FAISenseID) {
        if sense_id.is_valid() && (sense_id.0 as u32) < 32 {
            self.0 &= !(1u32 << sense_id.0);
        }
    }

    /// Return true when the given sense ID is accepted.
    pub fn should_respond_to(&self, sense_id: FAISenseID) -> bool {
        sense_id.is_valid() && (sense_id.0 as u32) < 32 && (self.0 & (1u32 << sense_id.0)) != 0
    }

    /// Clear all channels from the whitelist.
    pub fn clear(&mut self) {
        self.0 = 0;
    }
}

/// Team affiliation detection bitflags matching UE 6 FAISenseAffiliationFilter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FAISenseAffiliationFilter {
    pub detect_enemies: bool,
    pub detect_neutrals: bool,
    pub detect_friendlies: bool,
}

impl Default for FAISenseAffiliationFilter {
    /// Default filter detects enemies only.
    fn default() -> Self {
        Self {
            detect_enemies: true,
            detect_neutrals: false,
            detect_friendlies: false,
        }
    }
}

impl FAISenseAffiliationFilter {
    /// Evaluate whether `observer_team` should detect `target_team` under this filter.
    pub fn should_sense_team(
        &self,
        observer_team: FGenericTeamId,
        target_team: FGenericTeamId,
    ) -> bool {
        match FGenericTeamId::get_attitude(observer_team, target_team) {
            ETeamAttitude::Hostile => self.detect_enemies,
            ETeamAttitude::Neutral => self.detect_neutrals,
            ETeamAttitude::Friendly => self.detect_friendlies,
        }
    }
}

/// Perception stimulus payload matching UE 6 FAIStimulus.
#[derive(Debug, Clone, PartialEq)]
pub struct FAIStimulus {
    pub age: f32,
    pub expiration_age: f32,
    pub strength: f32,
    pub stimulus_location: FVector,
    pub receiver_location: FVector,
    pub tag: String,
    pub sense_id: FAISenseID,
    pub successfully_sensed: bool,
    pub expired: bool,
}

impl Default for FAIStimulus {
    /// Initialize a default inactive stimulus with infinite expiration age.
    fn default() -> Self {
        Self {
            age: 0.0,
            expiration_age: f32::MAX,
            strength: -1.0,
            stimulus_location: [0.0; 3],
            receiver_location: [0.0; 3],
            tag: String::new(),
            sense_id: FAISenseID::INVALID,
            successfully_sensed: false,
            expired: false,
        }
    }
}

impl FAIStimulus {
    pub const NEVER_HAPPENED_AGE: f32 = f32::MAX;

    /// Construct a fresh stimulus from sense, strength, locations, and expiration age.
    pub fn new(
        sense_id: FAISenseID,
        strength: f32,
        stimulus_location: FVector,
        receiver_location: FVector,
        successfully_sensed: bool,
        expiration_age: f32,
    ) -> Self {
        Self {
            age: 0.0,
            expiration_age,
            strength,
            stimulus_location,
            receiver_location,
            tag: String::new(),
            sense_id,
            successfully_sensed,
            expired: false,
        }
    }

    /// Advance stimulus age by `delta_seconds` and return true when it just expired.
    pub fn age_stimulus(&mut self, delta_seconds: f32) -> bool {
        self.age += delta_seconds;
        if self.age >= self.expiration_age {
            self.expired = true;
            self.successfully_sensed = false;
            return true;
        }
        false
    }

    /// Mark this stimulus as expired immediately.
    pub fn mark_expired(&mut self) {
        self.expired = true;
        self.successfully_sensed = false;
    }

    /// Return true while this stimulus is active and unexpired.
    pub fn is_active(&self) -> bool {
        self.successfully_sensed && !self.expired
    }
}

/// Registered perception listener snapshot matching UE 6 FPerceptionListener.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FPerceptionListener {
    pub listener_id: FPerceptionListenerID,
    pub owner_actor_id: u64,
    pub cached_location: FVector,
    pub cached_direction: FVector,
    pub team_id: FGenericTeamId,
    pub filter: FPerceptionChannelWhitelist,
    pub has_any_new_stimuli: bool,
}

impl FPerceptionListener {
    /// Return true when this listener accepts the specified sense ID.
    pub fn has_sense(&self, sense_id: FAISenseID) -> bool {
        self.filter.should_respond_to(sense_id)
    }

    /// Update cached listener transform in world space.
    pub fn update_listener_properties(&mut self, location: FVector, direction: FVector) {
        self.cached_location = location;
        self.cached_direction = direction;
    }
}
