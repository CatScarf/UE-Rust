use crate::ai_controller::{AAIController, EPathFollowingRequestResult};
use crate::ai_types::FAIMoveRequest;
use crate::behavior_tree_types::EBTNodeResult;
use crate::blackboard_component::UBlackboardComponent;
use crate::bt_task_blackboard_base::UBTTask_BlackboardBase;

/// Pathfinding movement task matching UE 6 UBTTask_MoveTo.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTTask_MoveTo {
    pub base: UBTTask_BlackboardBase,
    pub acceptable_radius: f32,
    pub observe_blackboard_value_tolerance: f32,
    pub allow_strafe: bool,
    pub allow_partial_path: bool,
    pub track_moving_goal: bool,
    pub project_goal_location: bool,
    pub reach_test_includes_agent_radius: bool,
    pub reach_test_includes_goal_radius: bool,
}

impl Default for UBTTask_MoveTo {
    /// Initialize MoveTo defaults matching UE 6 constructor (5 cm acceptable radius).
    fn default() -> Self {
        Self {
            base: UBTTask_BlackboardBase::default(),
            acceptable_radius: 5.0,
            observe_blackboard_value_tolerance: 4.75,
            allow_strafe: false,
            allow_partial_path: true,
            track_moving_goal: true,
            project_goal_location: true,
            reach_test_includes_agent_radius: true,
            reach_test_includes_goal_radius: true,
        }
    }
}

impl UBTTask_MoveTo {
    /// Issue a move request on `controller` toward the configured blackboard actor or vector.
    pub fn execute_task(
        &self,
        controller: &mut AAIController,
        blackboard: &UBlackboardComponent,
    ) -> EBTNodeResult {
        let key = &self.base.blackboard_key.selected_key_name;
        let mut req = if let Some(actor_id) = blackboard.get_value_as_object(key) {
            FAIMoveRequest::to_actor(actor_id)
        } else if let Some(loc) = blackboard.get_value_as_vector(key) {
            FAIMoveRequest::to_location(loc)
        } else {
            return EBTNodeResult::Failed;
        };
        req.acceptance_radius = self.acceptable_radius;
        req.allow_partial_path = self.allow_partial_path;
        req.can_strafe = self.allow_strafe;
        req.reach_test_includes_agent_radius = self.reach_test_includes_agent_radius;
        req.reach_test_includes_goal_radius = self.reach_test_includes_goal_radius;

        match controller.move_to(&req).0 {
            EPathFollowingRequestResult::AlreadyAtGoal => EBTNodeResult::Succeeded,
            EPathFollowingRequestResult::RequestSuccessful => EBTNodeResult::InProgress,
            EPathFollowingRequestResult::Failed => EBTNodeResult::Failed,
        }
    }
}
