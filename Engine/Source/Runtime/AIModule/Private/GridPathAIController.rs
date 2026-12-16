use crate::ai_controller::AAIController;

/// AI controller preset using local grid path following matching UE 6 AGridPathAIController.
#[derive(Default)]
pub struct AGridPathAIController {
    pub base: AAIController,
    pub local_grid_enabled: bool,
}

impl AGridPathAIController {
    /// Construct a local-grid path-following AI controller.
    pub fn new(controller_id: u64) -> Self {
        Self {
            base: AAIController::new(controller_id),
            local_grid_enabled: true,
        }
    }
}
