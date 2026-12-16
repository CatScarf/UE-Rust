use crate::ai_controller::AAIController;
use crate::behavior_tree_types::EBTNodeResult;
use crate::blackboard_component::UBlackboardComponent;
use crate::bt_task_move_to::UBTTask_MoveTo;

/// Straight-line movement task bypassing pathfinding matching UE 6 UBTTask_MoveDirectlyToward.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTTask_MoveDirectlyToward {
    pub base: UBTTask_MoveTo,
    pub disable_path_update_on_goal_location_change: bool,
    pub project_vector_goal_to_navigation: bool,
}

impl Default for UBTTask_MoveDirectlyToward {
    /// Initialize direct move task without navmesh pathing.
    fn default() -> Self {
        Self {
            base: UBTTask_MoveTo::default(),
            disable_path_update_on_goal_location_change: false,
            project_vector_goal_to_navigation: false,
        }
    }
}

impl UBTTask_MoveDirectlyToward {
    /// Execute direct movement request via `controller`.
    pub fn execute_task(
        &self,
        controller: &mut AAIController,
        blackboard: &UBlackboardComponent,
    ) -> EBTNodeResult {
        self.base.execute_task(controller, blackboard)
    }
}
