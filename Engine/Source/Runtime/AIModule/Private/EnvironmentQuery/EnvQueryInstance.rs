use crate::env_query_types::{
    EEnvQueryRunMode, EEnvQueryStatus, FEnvNamedValue, FEnvQueryItem, FEnvQueryResult,
};

/// Live execution state for a single EQS query matching UE 6 FEnvQueryInstance.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FEnvQueryInstance {
    pub query_id: i32,
    pub owner_actor_id: u64,
    pub query_name: String,
    pub mode: EEnvQueryRunMode,
    pub status: EEnvQueryStatus,
    pub option_index: i32,
    pub current_test: i32,
    pub current_test_starting_item: usize,
    pub num_valid_items: usize,
    pub start_time: f64,
    pub total_execution_time: f64,
    pub named_params: Vec<FEnvNamedValue>,
    pub items: Vec<FEnvQueryItem>,
}

impl FEnvQueryInstance {
    /// Create a processing query instance for `owner_actor_id`.
    pub fn new(
        query_id: i32,
        owner_actor_id: u64,
        query_name: impl Into<String>,
        mode: EEnvQueryRunMode,
    ) -> Self {
        Self {
            query_id,
            owner_actor_id,
            query_name: query_name.into(),
            mode,
            status: EEnvQueryStatus::Processing,
            option_index: 0,
            current_test: -1,
            current_test_starting_item: 0,
            num_valid_items: 0,
            start_time: 0.0,
            total_execution_time: 0.0,
            named_params: Vec::new(),
            items: Vec::new(),
        }
    }

    /// Lookup a named float parameter bound to this query instance.
    pub fn get_named_param(&self, name: &str) -> Option<f32> {
        self.named_params
            .iter()
            .find(|p| p.param_name == name)
            .map(|p| p.value)
    }

    /// Discard filtered items, sort surviving items descending by score, and finalize status.
    pub fn finalize_query(&mut self, random_unit: f32) -> FEnvQueryResult {
        self.items.retain(|item| !item.is_discarded);
        self.items.sort_by(|a, b| b.score.total_cmp(&a.score));
        self.num_valid_items = self.items.len();

        if self.items.is_empty() {
            self.status = EEnvQueryStatus::Failed;
        } else {
            self.status = EEnvQueryStatus::Success;
            match self.mode {
                EEnvQueryRunMode::SingleResult => {
                    self.items.truncate(1);
                }
                EEnvQueryRunMode::RandomBest5Pct => {
                    let top_n = ((self.items.len() as f32 * 0.05).ceil() as usize).max(1);
                    let pick =
                        ((random_unit.clamp(0.0, 0.9999) * top_n as f32) as usize).min(top_n - 1);
                    let chosen = self.items[pick].clone();
                    self.items = vec![chosen];
                }
                EEnvQueryRunMode::RandomBest25Pct => {
                    let top_n = ((self.items.len() as f32 * 0.25).ceil() as usize).max(1);
                    let pick =
                        ((random_unit.clamp(0.0, 0.9999) * top_n as f32) as usize).min(top_n - 1);
                    let chosen = self.items[pick].clone();
                    self.items = vec![chosen];
                }
                EEnvQueryRunMode::AllMatching => {}
            }
        }

        FEnvQueryResult {
            query_id: self.query_id,
            option_index: self.option_index,
            status: self.status,
            items: self.items.clone(),
        }
    }
}
