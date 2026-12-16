use crate::behavior_tree_types::{EBTNodeResult, FBlackboardKeySelector};
use crate::blackboard_component::UBlackboardComponent;
use crate::bt_task_wait::UBTTask_Wait;

/// Blackboard-driven delay task matching UE 6 UBTTask_WaitBlackboardTime.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTTask_WaitBlackboardTime {
    pub base: UBTTask_Wait,
    pub blackboard_key: FBlackboardKeySelector,
}

impl UBTTask_WaitBlackboardTime {
    /// Start waiting using the float duration stored in `blackboard_key`.
    pub fn execute_task(
        &mut self,
        blackboard: &UBlackboardComponent,
        jitter_unit: f32,
    ) -> EBTNodeResult {
        self.base.wait_time = blackboard.get_value_as_float(&self.blackboard_key.selected_key_name);
        self.base.execute_task(jitter_unit)
    }
}
