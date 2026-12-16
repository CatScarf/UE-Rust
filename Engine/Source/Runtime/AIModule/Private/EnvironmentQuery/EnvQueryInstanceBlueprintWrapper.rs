use crate::env_query_types::{EEnvQueryRunMode, FEnvQueryResult};
use ue_core::transform::FVector;

/// Blueprint-facing wrapper around an EQS query result matching UE 6 UEnvQueryInstanceBlueprintWrapper.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UEnvQueryInstanceBlueprintWrapper {
    pub query_id: i32,
    pub option_index: i32,
    pub run_mode: EEnvQueryRunMode,
    pub query_result: Option<FEnvQueryResult>,
}

impl UEnvQueryInstanceBlueprintWrapper {
    /// Store a completed query result on this wrapper.
    pub fn set_result(&mut self, result: FEnvQueryResult) {
        self.query_id = result.query_id;
        self.option_index = result.option_index;
        self.query_result = Some(result);
    }

    /// Return the score of item at `item_index`, or `-1.0` when unavailable.
    pub fn get_item_score(&self, item_index: usize) -> f32 {
        self.query_result
            .as_ref()
            .and_then(|r| r.items.get(item_index))
            .map(|i| i.score)
            .unwrap_or(-1.0)
    }

    /// Return all result locations from the completed query.
    pub fn get_results_as_locations(&self) -> Vec<FVector> {
        self.query_result
            .as_ref()
            .map(|r| r.items.iter().map(|i| i.location).collect())
            .unwrap_or_default()
    }

    /// Return all non-zero actor IDs from the completed query.
    pub fn get_results_as_actors(&self) -> Vec<u64> {
        self.query_result
            .as_ref()
            .map(|r| {
                r.items
                    .iter()
                    .filter(|i| i.actor_id != 0)
                    .map(|i| i.actor_id)
                    .collect()
            })
            .unwrap_or_default()
    }
}
