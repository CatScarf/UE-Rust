use crate::ai_resources::EAIResource;
use crate::tasks_ai_task::UAITask;

/// Gameplay task claiming the AI Logic resource to pause behavior tree execution matching UE 6 UAITask_LockLogic.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UAITask_LockLogic {
    pub base: UAITask,
}

impl Default for UAITask_LockLogic {
    /// Construct a logic-locking task claiming `EAIResource::Logic`.
    fn default() -> Self {
        let mut base = UAITask::default();
        base.claimed_resources.add(EAIResource::Logic);
        base.required_resources.add(EAIResource::Logic);
        Self { base }
    }
}
