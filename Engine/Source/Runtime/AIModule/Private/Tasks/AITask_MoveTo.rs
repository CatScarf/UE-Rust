use crate::ai_controller::{AAIController, EPathFollowingRequestResult};
use crate::ai_resources::EAIResource;
use crate::ai_types::{FAIMoveRequest, FAIRequestID};
use crate::tasks_ai_task::{EAITaskState, UAITask};

/// Async movement task wrapping AAIController::move_to matching UE 6 UAITask_MoveTo.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UAITask_MoveTo {
    pub base: UAITask,
    pub move_request: FAIMoveRequest,
    pub move_request_id: FAIRequestID,
    pub move_result: EPathFollowingRequestResult,
}

impl Default for UAITask_MoveTo {
    /// Construct a movement task claiming `EAIResource::Movement`.
    fn default() -> Self {
        let mut base = UAITask::default();
        base.claimed_resources.add(EAIResource::Movement);
        base.required_resources.add(EAIResource::Movement);
        Self {
            base,
            move_request: FAIMoveRequest::default(),
            move_request_id: FAIRequestID::INVALID,
            move_result: EPathFollowingRequestResult::Failed,
        }
    }
}

impl UAITask_MoveTo {
    /// Activate this move task on `controller` and record the issued request ID.
    pub fn perform_move_task(
        &mut self,
        controller: &mut AAIController,
    ) -> EPathFollowingRequestResult {
        self.base.ready_for_activation();
        let (res, req_id) = controller.move_to(&self.move_request);
        self.move_result = res;
        self.move_request_id = req_id;
        if res != EPathFollowingRequestResult::RequestSuccessful {
            self.base.state = EAITaskState::Finished;
        }
        res
    }
}
