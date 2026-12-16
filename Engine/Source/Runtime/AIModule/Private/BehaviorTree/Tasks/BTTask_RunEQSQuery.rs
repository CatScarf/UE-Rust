use crate::behavior_tree_types::EBTNodeResult;
use crate::blackboard_component::UBlackboardComponent;
use crate::bt_task_blackboard_base::UBTTask_BlackboardBase;
use crate::env_query_manager::UEnvQueryManager;
use crate::env_query_types::{EEnvQueryRunMode, FEnvQueryResult};

/// One-shot EQS execution task writing result to blackboard matching UE 6 UBTTask_RunEQSQuery.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTTask_RunEQSQuery {
    pub base: UBTTask_BlackboardBase,
    pub query_name: String,
    pub run_mode: EEnvQueryRunMode,
    pub update_bb_on_fail: bool,
    pub active_query_id: Option<i32>,
}

impl UBTTask_RunEQSQuery {
    /// Enqueue EQS query into `manager` and enter latent `InProgress` state.
    pub fn execute_task(
        &mut self,
        manager: &mut UEnvQueryManager,
        owner_actor_id: u64,
    ) -> EBTNodeResult {
        if self.query_name.is_empty() {
            return EBTNodeResult::Failed;
        }
        let id = manager.run_query(owner_actor_id, self.query_name.clone(), self.run_mode);
        self.active_query_id = Some(id);
        EBTNodeResult::InProgress
    }

    /// Consume EQS completion result, update blackboard key, and return final task status.
    pub fn on_query_finished(
        &mut self,
        result: &FEnvQueryResult,
        blackboard: &mut UBlackboardComponent,
    ) -> EBTNodeResult {
        self.active_query_id = None;
        let key = &self.base.blackboard_key.selected_key_name;
        if result.is_successful() {
            if let Some(actor_id) = result.get_item_as_actor(0) {
                blackboard.set_value_as_object(key, actor_id);
            } else if let Some(loc) = result.get_item_as_location(0) {
                blackboard.set_value_as_vector(key, loc);
            }
            EBTNodeResult::Succeeded
        } else {
            if self.update_bb_on_fail {
                let key_id = blackboard.get_key_id(key);
                blackboard.clear_value(key_id);
            }
            EBTNodeResult::Failed
        }
    }
}
