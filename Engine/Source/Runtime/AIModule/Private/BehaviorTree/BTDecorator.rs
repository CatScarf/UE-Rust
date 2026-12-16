use crate::behavior_tree_types::EBTFlowAbortMode;
use crate::bt_auxiliary_node::UBTAuxiliaryNode;

/// Base conditional decorator state matching UE 6 UBTDecorator.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTDecorator {
    pub base: UBTAuxiliaryNode,
    pub inverse_condition: bool,
    pub flow_abort_mode: EBTFlowAbortMode,
}

impl UBTDecorator {
    /// Construct a named decorator with optional condition inversion.
    pub fn new(
        name: impl Into<String>,
        inverse_condition: bool,
        flow_abort_mode: EBTFlowAbortMode,
    ) -> Self {
        Self {
            base: UBTAuxiliaryNode::new(name, 0),
            inverse_condition,
            flow_abort_mode,
        }
    }

    /// Apply `inverse_condition` to a raw condition result matching UE 6 UBTDecorator::WrappedCanExecute.
    pub fn apply_inversion(&self, raw_result: bool) -> bool {
        if self.inverse_condition {
            !raw_result
        } else {
            raw_result
        }
    }
}
