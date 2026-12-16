use crate::ai_controller::AAIController;
use crate::ai_types::{FAIMoveRequest, FAIRequestID};
use ue_core::transform::FVector;

/// Blueprint-callable AI helper utilities matching UE 6 UAIBlueprintHelperLibrary.
pub struct UAIBlueprintHelperLibrary;

impl UAIBlueprintHelperLibrary {
    /// Issue a simple move-to-location command on `controller`.
    pub fn simple_move_to_location(controller: &mut AAIController, goal: FVector) -> FAIRequestID {
        let (_, req_id) = controller.move_to(&FAIMoveRequest::to_location(goal));
        req_id
    }

    /// Issue a simple move-to-actor command on `controller`.
    pub fn simple_move_to_actor(
        controller: &mut AAIController,
        actor_id: u64,
        actor_location: FVector,
    ) -> FAIRequestID {
        let req = FAIMoveRequest {
            goal_actor_id: Some(actor_id),
            goal_location: actor_location,
            ..FAIMoveRequest::default()
        };
        let (_, req_id) = controller.move_to(&req);
        req_id
    }

    /// Return the current path corner index count remaining on `controller`.
    pub fn get_current_path_points(controller: &AAIController) -> Vec<FVector> {
        controller
            .path_following_component
            .corners()
            .copied()
            .collect()
    }
}
