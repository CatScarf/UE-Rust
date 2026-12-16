use crate::behavior_tree_types::EBTNodeResult;
use crate::blackboard_component::UBlackboardComponent;
use crate::blackboard_key_type::FBlackboardValue;
use crate::bt_task_blackboard_base::UBTTask_BlackboardBase;

/// Blackboard write task matching UE 6 UBTTask_SetKeyValue.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTTask_SetKeyValue {
    pub base: UBTTask_BlackboardBase,
    pub value: FBlackboardValue,
}

impl UBTTask_SetKeyValue {
    /// Write `self.value` into the configured key on `blackboard`.
    pub fn execute_task(&self, blackboard: &mut UBlackboardComponent) -> EBTNodeResult {
        let key = blackboard.get_key_id(&self.base.blackboard_key.selected_key_name);
        if blackboard.set_value(key, self.value.clone()) {
            EBTNodeResult::Succeeded
        } else {
            EBTNodeResult::Failed
        }
    }
}
