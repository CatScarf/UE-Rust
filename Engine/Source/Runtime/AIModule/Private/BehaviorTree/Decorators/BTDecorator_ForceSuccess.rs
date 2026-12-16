use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_decorator::UBTDecorator;

/// Result-coercing decorator converting failure to success matching UE 6 UBTDecorator_ForceSuccess.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTDecorator_ForceSuccess {
    pub base: UBTDecorator,
}

impl UBTDecorator_ForceSuccess {
    /// Coerce `Failed` results into `Succeeded` matching UE 6 UBTDecorator_ForceSuccess::OnNodeProcessed.
    pub fn transform_result(result: EBTNodeResult) -> EBTNodeResult {
        if result == EBTNodeResult::Failed {
            EBTNodeResult::Succeeded
        } else {
            result
        }
    }
}
