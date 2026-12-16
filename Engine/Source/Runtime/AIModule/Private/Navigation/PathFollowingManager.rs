use crate::EPathFollowingResult;
use crate::ai_controller::AAIController;

/// Static path-following coordinator matching UE 6 UPathFollowingManager.
pub struct UPathFollowingManager;

impl UPathFollowingManager {
    /// Abort any active movement on `controller`.
    pub fn stop_movement(controller: &mut AAIController) {
        controller.stop_movement();
    }

    /// Return true when `controller` is actively following a path.
    pub fn is_following_a_path(controller: &AAIController) -> bool {
        controller.get_move_status() == EPathFollowingResult::Moving
    }
}
