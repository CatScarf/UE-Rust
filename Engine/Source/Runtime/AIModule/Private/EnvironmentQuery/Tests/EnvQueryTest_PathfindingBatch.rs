use crate::env_query_test_pathfinding::UEnvQueryTest_Pathfinding;

/// Batched navmesh pathfinding EQS test matching UE 6 UEnvQueryTest_PathfindingBatch.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, PartialEq)]
pub struct UEnvQueryTest_PathfindingBatch {
    pub base: UEnvQueryTest_Pathfinding,
    pub scan_range_multiplier: f32,
}

impl Default for UEnvQueryTest_PathfindingBatch {
    /// Initialize batched pathfinding test with 1.0 scan range multiplier.
    fn default() -> Self {
        Self {
            base: UEnvQueryTest_Pathfinding::default(),
            scan_range_multiplier: 1.0,
        }
    }
}
