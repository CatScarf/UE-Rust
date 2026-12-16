use crate::ai_types::{EAIRequestPriority, FAIRequestID, FAIResourceLock};

/// Result status carried inside an AI message matching UE 6 FAIMessage::EStatus.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EAIMessageStatus {
    Failure = 0,
    #[default]
    Success = 1,
}

/// Asynchronous message routed to UBrainComponent observers matching UE 6 FAIMessage.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FAIMessage {
    pub message_name: String,
    pub sender_id: u64,
    pub request_id: FAIRequestID,
    pub status: EAIMessageStatus,
    pub message_flags: u8,
}

impl FAIMessage {
    /// Construct a named message with request ID and status.
    pub fn new(
        message_name: impl Into<String>,
        sender_id: u64,
        request_id: FAIRequestID,
        status: EAIMessageStatus,
    ) -> Self {
        Self {
            message_name: message_name.into(),
            sender_id,
            request_id,
            status,
            message_flags: 0,
        }
    }
}

/// Abstract AI brain component handling logic start/pause/stop, resource locks, and message queues matching UE 6 UBrainComponent.
#[derive(Debug, Default, Clone)]
pub struct UBrainComponent {
    pub is_running: bool,
    pub is_paused: bool,
    pub pause_reason: String,
    pub resource_lock: FAIResourceLock,
    pub pending_messages: Vec<FAIMessage>,
}

impl UBrainComponent {
    pub const AI_MESSAGE_MOVE_FINISHED: &'static str = "MoveFinished";
    pub const AI_MESSAGE_REPATH_FAILED: &'static str = "RepathFailed";
    pub const AI_MESSAGE_QUERY_FINISHED: &'static str = "QueryFinished";

    /// Start AI brain logic execution.
    pub fn start_logic(&mut self) {
        self.is_running = true;
        self.is_paused = false;
        self.pause_reason.clear();
    }

    /// Restart AI brain logic from scratch.
    pub fn restart_logic(&mut self) {
        self.stop_logic("Restart");
        self.start_logic();
    }

    /// Stop AI brain logic with an explanatory `reason`.
    pub fn stop_logic(&mut self, reason: &str) {
        self.is_running = false;
        self.is_paused = false;
        self.pause_reason = reason.to_string();
    }

    /// Pause AI brain logic with `reason`.
    pub fn pause_logic(&mut self, reason: &str) {
        self.is_paused = true;
        self.pause_reason = reason.to_string();
    }

    /// Resume AI brain logic if previously paused.
    pub fn resume_logic(&mut self, _reason: &str) {
        self.is_paused = false;
        self.pause_reason.clear();
    }

    /// Enqueue an AI message for observer delivery matching UE 6 UBrainComponent::HandleMessage.
    pub fn handle_message(&mut self, message: FAIMessage) {
        self.pending_messages.push(message);
    }

    /// Lock brain logic at `priority`.
    pub fn lock_resource(&mut self, priority: EAIRequestPriority) {
        self.resource_lock.set_lock(priority);
    }

    /// Release brain logic lock at `priority`.
    pub fn clear_resource_lock(&mut self, priority: EAIRequestPriority) {
        self.resource_lock.clear_lock(priority);
    }
}
