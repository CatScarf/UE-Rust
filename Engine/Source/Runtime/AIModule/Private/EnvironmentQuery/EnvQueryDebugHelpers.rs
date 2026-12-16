use crate::env_query_instance::FEnvQueryInstance;

/// Recorded EQS debug snapshot matching UE 6 EQSDebugger::FEnvQueryInfo.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FEnvQueryDebugSnapshot {
    pub query_id: i32,
    pub query_name: String,
    pub num_items: usize,
    pub best_score: f32,
    pub total_execution_time: f64,
}

/// Helper utilities for EQS debug snapshot capture matching UE 6 EnvQueryDebugHelpers.
pub struct FEnvQueryDebugHelpers;

impl FEnvQueryDebugHelpers {
    /// Capture a compact debug snapshot from `instance`.
    pub fn capture_snapshot(instance: &FEnvQueryInstance) -> FEnvQueryDebugSnapshot {
        let best_score = instance
            .items
            .iter()
            .filter(|i| !i.is_discarded)
            .map(|i| i.score)
            .fold(f32::NEG_INFINITY, f32::max);
        FEnvQueryDebugSnapshot {
            query_id: instance.query_id,
            query_name: instance.query_name.clone(),
            num_items: instance.items.len(),
            best_score: if best_score.is_finite() {
                best_score
            } else {
                0.0
            },
            total_execution_time: instance.total_execution_time,
        }
    }
}
