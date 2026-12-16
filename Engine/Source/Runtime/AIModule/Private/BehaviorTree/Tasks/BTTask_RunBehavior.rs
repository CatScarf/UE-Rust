use crate::behavior_tree::UBehaviorTree;
use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_node::UBTTaskNode;

/// Static subtree execution task matching UE 6 UBTTask_RunBehavior.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTTask_RunBehavior {
    pub base: UBTTaskNode,
    pub behavior_asset: Option<UBehaviorTree>,
}

impl UBTTask_RunBehavior {
    /// Return `InProgress` when a subtree asset is configured, else `Failed`.
    pub fn execute_task(&self) -> EBTNodeResult {
        if self.behavior_asset.is_some() {
            EBTNodeResult::InProgress
        } else {
            EBTNodeResult::Failed
        }
    }
}
