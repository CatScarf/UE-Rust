use crate::behavior_tree_types::EBTNodeResult;
use crate::bt_decorator::UBTDecorator;

/// Repeat-until-result decorator matching UE 6 UBTDecorator_LoopUntil.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UBTDecorator_LoopUntil {
    pub base: UBTDecorator,
    pub required_result: EBTNodeResult,
}

impl Default for UBTDecorator_LoopUntil {
    /// Initialize loop-until decorator waiting for `EBTNodeResult::Succeeded`.
    fn default() -> Self {
        Self {
            base: UBTDecorator::default(),
            required_result: EBTNodeResult::Succeeded,
        }
    }
}

impl UBTDecorator_LoopUntil {
    /// Return true when `child_result` has not yet matched `required_result`.
    pub fn should_repeat(&self, child_result: EBTNodeResult) -> bool {
        child_result != self.required_result
    }
}
