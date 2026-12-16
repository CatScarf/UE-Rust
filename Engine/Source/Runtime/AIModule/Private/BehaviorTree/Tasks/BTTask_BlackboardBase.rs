use crate::behavior_tree_types::FBlackboardKeySelector;
use crate::bt_task_node::UBTTaskNode;

/// Blackboard-keyed task base matching UE 6 UBTTask_BlackboardBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTTask_BlackboardBase {
    pub base: UBTTaskNode,
    pub blackboard_key: FBlackboardKeySelector,
}
