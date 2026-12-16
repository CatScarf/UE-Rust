use ue_core::transform::FVector;

/// Navigation path update event type matching UE 6 ENavPathEvent.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ENavPathEvent {
    #[default]
    Cleared = 0,
    NewPath = 1,
    UpdatedDueToGoalMoved = 2,
    UpdatedDueToNavigationChanged = 3,
    Invalidated = 4,
    RePathFailed = 5,
    MetaPathUpdate = 6,
    Custom = 7,
}

/// Single waypoint along a navigation path matching UE 6 FNavPathPoint.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FNavPathPoint {
    pub location: FVector,
    pub node_ref: u64,
    pub flags: u32,
}

impl FNavPathPoint {
    /// Construct a path point at `location` with default flags.
    pub fn new(location: FVector) -> Self {
        Self {
            location,
            node_ref: 0,
            flags: 0,
        }
    }
}

/// Resolved navigation path with invalidation and goal-tether tracking matching UE 6 FNavigationPath.
#[derive(Debug, Clone, PartialEq)]
pub struct FNavigationPath {
    pub path_points: Vec<FNavPathPoint>,
    pub shortcut_node_refs: Vec<u64>,
    pub is_up_to_date: bool,
    pub is_ready: bool,
    pub is_partial: bool,
    pub reached_search_limit: bool,
    pub error_start_location_non_navigable: bool,
    pub error_end_location_non_navigable: bool,
    pub do_auto_update_on_invalidation: bool,
    pub ignore_invalidation: bool,
    pub update_start_point_on_repath: bool,
    pub update_end_point_on_repath: bool,
    pub waiting_for_repath: bool,
    pub observing_goal_actor: bool,
    pub last_update_timestamp: f64,
    pub goal_actor_location_tether_distance_sq: f64,
    pub goal_actor_last_location: FVector,
}

impl Default for FNavigationPath {
    /// Construct an empty uninitialized navigation path matching UE 6 FNavigationPath defaults.
    fn default() -> Self {
        Self {
            path_points: Vec::new(),
            shortcut_node_refs: Vec::new(),
            is_up_to_date: true,
            is_ready: false,
            is_partial: false,
            reached_search_limit: false,
            error_start_location_non_navigable: false,
            error_end_location_non_navigable: false,
            do_auto_update_on_invalidation: true,
            ignore_invalidation: false,
            update_start_point_on_repath: true,
            update_end_point_on_repath: true,
            waiting_for_repath: false,
            observing_goal_actor: false,
            last_update_timestamp: -1.0,
            goal_actor_location_tether_distance_sq: -1.0,
            goal_actor_last_location: [0.0; 3],
        }
    }
}

impl FNavigationPath {
    /// Construct a ready path from an explicit list of world points.
    pub fn from_points(points: &[FVector]) -> Self {
        let mut path = Self {
            path_points: points.iter().copied().map(FNavPathPoint::new).collect(),
            ..Self::default()
        };
        path.mark_ready();
        path
    }

    /// Reset transient path geometry and status flags while preserving observation settings.
    pub fn reset_for_repath(&mut self) {
        self.shortcut_node_refs.clear();
        self.path_points.clear();
        self.is_up_to_date = true;
        self.is_ready = false;
        self.is_partial = false;
        self.reached_search_limit = false;
        self.error_start_location_non_navigable = false;
        self.error_end_location_non_navigable = false;
    }

    /// Mark this path ready for consumption.
    pub fn mark_ready(&mut self) {
        self.is_ready = true;
    }

    /// Return true when the path is ready and has at least two waypoints.
    pub fn is_valid(&self) -> bool {
        self.is_ready && self.path_points.len() >= 2
    }

    /// Return the start location of the path, or `[0, 0, 0]` when empty.
    pub fn get_start_location(&self) -> FVector {
        self.path_points.first().map_or([0.0; 3], |p| p.location)
    }

    /// Return the end location of the path, or `[0, 0, 0]` when empty.
    pub fn get_end_location(&self) -> FVector {
        self.path_points.last().map_or([0.0; 3], |p| p.location)
    }

    /// Compute total Euclidean length along all segments starting from `start_index`.
    pub fn get_length_from_position(&self, start_position: FVector, start_index: usize) -> f64 {
        if start_index >= self.path_points.len() {
            return 0.0;
        }
        let mut total = dist(start_position, self.path_points[start_index].location);
        for pair in self.path_points[start_index..].windows(2) {
            total += dist(pair[0].location, pair[1].location);
        }
        total
    }

    /// Compute total Euclidean length of the entire path.
    pub fn get_length(&self) -> f64 {
        self.path_points
            .windows(2)
            .map(|pair| dist(pair[0].location, pair[1].location))
            .sum()
    }

    /// Check whether `current_goal` moved farther than the configured tether distance squared.
    pub fn has_goal_moved_beyond_tether(&self, current_goal: FVector) -> bool {
        if !self.observing_goal_actor || self.goal_actor_location_tether_distance_sq < 0.0 {
            return false;
        }
        let dx = current_goal[0] - self.goal_actor_last_location[0];
        let dy = current_goal[1] - self.goal_actor_last_location[1];
        let dz = current_goal[2] - self.goal_actor_last_location[2];
        dx * dx + dy * dy + dz * dz > self.goal_actor_location_tether_distance_sq
    }
}

/// Return Euclidean distance between two 3D points.
fn dist(a: FVector, b: FVector) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}
