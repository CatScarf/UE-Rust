use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_task_node::UBTTaskNode;

/// Blueprint-extensible behavior tree task matching UE 6 UBTTask_BlueprintBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTTask_BlueprintBase {
    pub base: UBTTaskNode,
    pub show_property_details: bool,
    pub is_aborting: bool,
    pub current_result: EBTNodeResult,
}

impl UBTTask_BlueprintBase {
    /// Complete blueprint task execution with `success`.
    pub fn finish_execute(&mut self, success: bool) -> EBTNodeResult {
        self.current_result = if success {
            EBTNodeResult::Succeeded
        } else {
            EBTNodeResult::Failed
        };
        self.current_result
    }

    /// Complete latent abort sequence.
    pub fn finish_abort(&mut self) -> EBTNodeResult {
        self.is_aborting = false;
        self.current_result = EBTNodeResult::Aborted;
        self.current_result
    }
}
