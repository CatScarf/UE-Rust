use crate::behavior_tree_types::FBlackboardKeySelector;
use crate::bt_service::UBTService;

/// Blackboard-keyed service base matching UE 6 UBTService_BlackboardBase.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTService_BlackboardBase {
    pub base: UBTService,
    pub blackboard_key: FBlackboardKeySelector,
}
