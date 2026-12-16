use navigation_system::nav_mesh_nav_mesh_path::FNavMeshPath;
use navigation_system::navigation_path::FNavPathPoint;
use ue_core::transform::FVector;

/// Reason for advancing a meta navigation path section matching UE 6 EMetaPathUpdateReason.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EMetaPathUpdateReason {
    #[default]
    PathFinished = 0,
    MoveTick = 1,
}

/// Multi-waypoint sectioned navmesh path switching smoothly between macro waypoints matching UE 6 FMetaNavMeshPath.
#[derive(Debug, Clone, PartialEq)]
pub struct FMetaNavMeshPath {
    pub base: FNavMeshPath,
    pub waypoints: Vec<FVector>,
    pub target_waypoint_idx: usize,
    pub waypoint_switch_radius: f32,
    pub approximate_length: f64,
    pub path_goal_tether_distance: f32,
}

impl Default for FMetaNavMeshPath {
    /// Construct a meta navmesh path with UE 6 default switch radius `200.0`.
    fn default() -> Self {
        Self {
            base: FNavMeshPath::default(),
            waypoints: Vec::new(),
            target_waypoint_idx: 0,
            waypoint_switch_radius: 200.0,
            approximate_length: 0.0,
            path_goal_tether_distance: 0.0,
        }
    }
}

impl FMetaNavMeshPath {
    /// Assign macro `waypoints` before traversal starts and mark the path ready.
    pub fn set_waypoints(&mut self, waypoints: Vec<FVector>) -> bool {
        if self.target_waypoint_idx != 0 {
            return false;
        }
        self.waypoints = waypoints;
        self.approximate_length = self.waypoints.windows(2).map(|w| dist(w[0], w[1])).sum();
        self.base.base.path_points.clear();
        if self.waypoints.len() >= 2 {
            self.base
                .base
                .path_points
                .push(FNavPathPoint::new(self.waypoints[0]));
            if let Some(&last) = self.waypoints.last() {
                self.base.base.path_points.push(FNavPathPoint::new(last));
            }
        }
        self.base.base.mark_ready();
        true
    }

    /// Advance to the next waypoint section when `agent_location` enters `waypoint_switch_radius`.
    pub fn conditional_move_to_next_section(
        &mut self,
        agent_location: FVector,
        reason: EMetaPathUpdateReason,
    ) -> bool {
        if self.target_waypoint_idx + 1 >= self.waypoints.len() {
            return false;
        }
        let target = self.waypoints[self.target_waypoint_idx];
        let should_advance = reason == EMetaPathUpdateReason::PathFinished
            || dist(agent_location, target) <= f64::from(self.waypoint_switch_radius);
        if should_advance {
            self.target_waypoint_idx += 1;
            return true;
        }
        false
    }

    /// Return true when the active target is the final waypoint.
    pub fn is_last_section(&self) -> bool {
        self.waypoints.is_empty() || self.target_waypoint_idx + 1 >= self.waypoints.len()
    }
}

/// Return Euclidean distance between two 3D points.
fn dist(a: FVector, b: FVector) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}
