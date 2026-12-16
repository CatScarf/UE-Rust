use crate::ai_perception_types::FAISenseID;

/// Sense notification mode matching UE 6 EAISenseNotifyType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EAISenseNotifyType {
    #[default]
    OnEveryPerception = 0,
    OnPerceptionChange = 1,
}

/// Base AI sense configuration matching UE 6 UAISenseConfig.
#[derive(Debug, Clone, PartialEq)]
pub struct UAISenseConfig {
    pub sense_id: FAISenseID,
    pub max_age: f32,
    pub starts_enabled: bool,
    pub debug_color: [u8; 4],
}

impl Default for UAISenseConfig {
    /// Initialize sense config with infinite max age and enabled state.
    fn default() -> Self {
        Self {
            sense_id: FAISenseID::INVALID,
            max_age: 0.0,
            starts_enabled: true,
            debug_color: [255, 255, 255, 255],
        }
    }
}

/// Base AI sense runtime state matching UE 6 UAISense.
#[derive(Debug, Clone, PartialEq)]
pub struct UAISense {
    pub sense_id: FAISenseID,
    pub notify_type: EAISenseNotifyType,
    pub wants_new_pawn_notification: bool,
    pub auto_register_all_pawns_as_sources: bool,
    pub needs_forgetting_notification: bool,
    pub time_until_next_update: f32,
}

impl Default for UAISense {
    /// Initialize base sense suspended until an update is requested.
    fn default() -> Self {
        Self {
            sense_id: FAISenseID::INVALID,
            notify_type: EAISenseNotifyType::OnEveryPerception,
            wants_new_pawn_notification: false,
            auto_register_all_pawns_as_sources: false,
            needs_forgetting_notification: false,
            time_until_next_update: Self::SUSPEND_NEXT_UPDATE,
        }
    }
}

impl UAISense {
    pub const SUSPEND_NEXT_UPDATE: f32 = f32::MAX;

    /// Schedule the sense to update on the next perception tick.
    pub fn request_immediate_update(&mut self) {
        self.time_until_next_update = 0.0;
    }

    /// Schedule the sense to update after `delay_seconds`.
    pub fn request_update_in_seconds(&mut self, delay_seconds: f32) {
        self.time_until_next_update = self.time_until_next_update.min(delay_seconds.max(0.0));
    }

    /// Advance countdown by `delta_seconds` and return true when due.
    pub fn tick_progress(&mut self, delta_seconds: f32) -> bool {
        if self.time_until_next_update == Self::SUSPEND_NEXT_UPDATE {
            return false;
        }
        self.time_until_next_update -= delta_seconds;
        self.time_until_next_update <= 0.0
    }
}
