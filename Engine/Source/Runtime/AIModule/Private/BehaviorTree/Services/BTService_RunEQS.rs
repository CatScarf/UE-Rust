use crate::blackboard_component::UBlackboardComponent;
use crate::bt_service_blackboard_base::UBTService_BlackboardBase;
use crate::env_query_manager::UEnvQueryManager;
use crate::env_query_types::{EEnvQueryRunMode, FEnvQueryResult};

/// Periodic EQS runner service updating a blackboard key matching UE 6 UBTService_RunEQS.
#[allow(non_camel_case_types)]
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UBTService_RunEQS {
    pub base: UBTService_BlackboardBase,
    pub query_name: String,
    pub run_mode: EEnvQueryRunMode,
    pub update_bb_on_fail: bool,
    pub active_query_id: Option<i32>,
}

impl UBTService_RunEQS {
    /// Submit an EQS request to `manager` for `owner_actor_id`.
    pub fn trigger_query(&mut self, manager: &mut UEnvQueryManager, owner_actor_id: u64) -> i32 {
        let id = manager.run_query(owner_actor_id, self.query_name.clone(), self.run_mode);
        self.active_query_id = Some(id);
        id
    }

    /// Write best EQS result location or actor ID into the configured blackboard key.
    pub fn on_query_finished(
        &mut self,
        result: &FEnvQueryResult,
        blackboard: &mut UBlackboardComponent,
    ) {
        self.active_query_id = None;
        let key = &self.base.blackboard_key.selected_key_name;
        if result.is_successful() {
            if let Some(actor_id) = result.get_item_as_actor(0) {
                blackboard.set_value_as_object(key, actor_id);
            } else if let Some(loc) = result.get_item_as_location(0) {
                blackboard.set_value_as_vector(key, loc);
            }
        } else if self.update_bb_on_fail {
            let key_id = blackboard.get_key_id(key);
            blackboard.clear_value(key_id);
        }
    }
}
