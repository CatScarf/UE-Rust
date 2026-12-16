use crate::env_query_instance::FEnvQueryInstance;
use crate::env_query_types::{EEnvQueryRunMode, EEnvQueryStatus, FEnvQueryResult};

/// World EQS scheduler and query queue matching UE 6 UEnvQueryManager.
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryManager {
    pub next_query_id: i32,
    pub max_allowed_testing_time: f64,
    pub test_queries_using_breadth: bool,
    pub query_count_warning_threshold: usize,
    pub running_queries: Vec<FEnvQueryInstance>,
    pub completed_results: Vec<FEnvQueryResult>,
}

impl Default for UEnvQueryManager {
    /// Initialize EQS manager with UE 6 default 10ms per-tick testing budget.
    fn default() -> Self {
        Self {
            next_query_id: 1,
            max_allowed_testing_time: 0.01,
            test_queries_using_breadth: true,
            query_count_warning_threshold: 0,
            running_queries: Vec::new(),
            completed_results: Vec::new(),
        }
    }
}

impl UEnvQueryManager {
    /// Enqueue a new query instance and return its assigned query ID.
    pub fn run_query(
        &mut self,
        owner_actor_id: u64,
        query_name: impl Into<String>,
        mode: EEnvQueryRunMode,
    ) -> i32 {
        let query_id = self.next_query_id;
        self.next_query_id = self.next_query_id.saturating_add(1);
        self.running_queries.push(FEnvQueryInstance::new(
            query_id,
            owner_actor_id,
            query_name,
            mode,
        ));
        query_id
    }

    /// Abort a queued or running query by ID.
    pub fn abort_query(&mut self, query_id: i32) -> bool {
        if let Some(q) = self
            .running_queries
            .iter_mut()
            .find(|q| q.query_id == query_id)
        {
            q.status = EEnvQueryStatus::Aborted;
            return true;
        }
        false
    }

    /// Finalize pending queries within the current tick and return completed count.
    pub fn tick(&mut self, random_unit: f32) -> usize {
        let mut finished = 0usize;
        for mut q in self.running_queries.drain(..) {
            if q.status == EEnvQueryStatus::Aborted {
                self.completed_results.push(FEnvQueryResult {
                    query_id: q.query_id,
                    option_index: q.option_index,
                    status: EEnvQueryStatus::Aborted,
                    items: Vec::new(),
                });
                finished += 1;
            } else {
                let res = q.finalize_query(random_unit);
                self.completed_results.push(res);
                finished += 1;
            }
        }
        finished
    }
}
