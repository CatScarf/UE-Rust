use crate::ai_controller::AAIController;

/// AI controller preset using Detour crowd avoidance matching UE 6 ADetourCrowdAIController.
#[derive(Default)]
pub struct ADetourCrowdAIController {
    pub base: AAIController,
    pub crowd_simulation_enabled: bool,
}

impl ADetourCrowdAIController {
    /// Construct a crowd-enabled AI controller.
    pub fn new(controller_id: u64) -> Self {
        Self {
            base: AAIController::new(controller_id),
            crowd_simulation_enabled: true,
        }
    }
}
