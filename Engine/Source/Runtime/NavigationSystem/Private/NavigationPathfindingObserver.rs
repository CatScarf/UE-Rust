use ue_core::transform::FVector;

/// Telemetry entry for a completed pathfinding query matching UE 6 NavigationPathfindingObserver.cpp.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FPathfindingQueryTelemetry {
    pub query_id: u32,
    pub start: FVector,
    pub end: FVector,
    pub succeeded: bool,
    pub is_partial: bool,
    pub path_length: f64,
    pub point_count: usize,
    pub elapsed_ms: f64,
}

/// Observer recording pathfinding query outcomes and latency statistics matching UE 6 FNavigationPathfindingObserver.
#[derive(Debug, Default, Clone)]
pub struct FNavigationPathfindingObserver {
    pub enabled: bool,
    pub entries: Vec<FPathfindingQueryTelemetry>,
}

impl FNavigationPathfindingObserver {
    /// Record a completed pathfinding query when enabled.
    pub fn on_pathfinding_complete(&mut self, entry: FPathfindingQueryTelemetry) {
        if self.enabled {
            self.entries.push(entry);
        }
    }

    /// Return the fraction of recorded queries that succeeded (`0.0` when empty).
    pub fn success_rate(&self) -> f64 {
        if self.entries.is_empty() {
            return 0.0;
        }
        let ok = self.entries.iter().filter(|e| e.succeeded).count();
        ok as f64 / self.entries.len() as f64
    }
}
