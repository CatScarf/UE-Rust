use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_node::UBTTaskNode;

/// Immediate fixed-result task matching UE 6 UBTTask_FinishWithResult.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UBTTask_FinishWithResult {
    pub base: UBTTaskNode,
    pub result: EBTNodeResult,
}

impl Default for UBTTask_FinishWithResult {
    /// Initialize finish task returning `EBTNodeResult::Succeeded`.
    fn default() -> Self {
        Self {
            base: UBTTaskNode::new("FinishWithResult"),
            result: EBTNodeResult::Succeeded,
        }
    }
}

impl UBTTask_FinishWithResult {
    /// Execute task and return the configured result immediately.
    pub fn execute_task(&self) -> EBTNodeResult {
        self.result
    }
}
