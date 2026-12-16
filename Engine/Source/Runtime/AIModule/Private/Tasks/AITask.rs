use crate::ai_resources::FAIResourceSet;

/// Execution lifecycle state for an AI gameplay task matching UE 6 EAITaskState.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EAITaskState {
    #[default]
    Uninitialized = 0,
    AwaitingActivation = 1,
    Paused = 2,
    Active = 3,
    Finished = 4,
}

/// Base gameplay task owned by an AAIController matching UE 6 UAITask.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UAITask {
    pub owner_controller_id: u64,
    pub priority: u8,
    pub state: EAITaskState,
    pub claimed_resources: FAIResourceSet,
    pub required_resources: FAIResourceSet,
}

impl UAITask {
    /// Transition this task to active state.
    pub fn ready_for_activation(&mut self) {
        self.state = EAITaskState::Active;
    }

    /// Pause this task while preserving state.
    pub fn pause(&mut self) {
        if self.state == EAITaskState::Active {
            self.state = EAITaskState::Paused;
        }
    }

    /// Resume a paused task.
    pub fn resume(&mut self) {
        if self.state == EAITaskState::Paused {
            self.state = EAITaskState::Active;
        }
    }

    /// Complete and deactivate this task.
    pub fn end_task(&mut self) {
        self.state = EAITaskState::Finished;
    }
}
