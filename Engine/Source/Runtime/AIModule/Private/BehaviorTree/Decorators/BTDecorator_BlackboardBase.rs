use crate::behavior_tree_types::FBlackboardKeySelector;
use crate::bt_decorator::UBTDecorator;

/// Blackboard-keyed decorator base matching UE 6 UBTDecorator_BlackboardBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct UBTDecorator_BlackboardBase {
    pub base: UBTDecorator,
    pub blackboard_key: FBlackboardKeySelector,
}
