use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_node::UBTTaskNode;

/// Base task waiting for a gameplay task lifecycle matching UE 6 UBTTask_GameplayTaskBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTTask_GameplayTaskBase {
    pub base: UBTTaskNode,
    pub wait_for_gameplay_task: bool,
}

impl Default for UBTTask_GameplayTaskBase {
    /// Initialize gameplay task base waiting for task completion by default.
    fn default() -> Self {
        Self {
            base: UBTTaskNode::new("GameplayTaskBase"),
            wait_for_gameplay_task: true,
        }
    }
}

impl UBTTask_GameplayTaskBase {
    /// Determine task result once the underlying gameplay task is launched.
    pub fn determine_task_result(&self, task_active: bool) -> EBTNodeResult {
        if self.wait_for_gameplay_task && task_active {
            EBTNodeResult::InProgress
        } else {
            EBTNodeResult::Succeeded
        }
    }
}
