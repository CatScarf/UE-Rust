use crate::navigation_path::FNavigationPath;
use ue_core::transform::FVector;

/// Portal edge shared between consecutive corridor polygons matching UE 6 FNavigationPortalEdge.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FNavigationPortalEdge {
    pub left: FVector,
    pub right: FVector,
    pub to_node: u64,
}

impl FNavigationPortalEdge {
    /// Return the midpoint of this portal segment.
    pub fn get_middle_point(&self) -> FVector {
        [
            0.5 * (self.left[0] + self.right[0]),
            0.5 * (self.left[1] + self.right[1]),
            0.5 * (self.left[2] + self.right[2]),
        ]
    }
}

/// Polygon-corridor navigation path with string-pulling and corridor length metrics matching UE 6 FNavMeshPath.
#[derive(Debug, Clone, PartialEq)]
pub struct FNavMeshPath {
    pub base: FNavigationPath,
    pub path_corridor: Vec<u64>,
    pub path_corridor_cost: Vec<f64>,
    pub custom_nav_link_ids: Vec<u64>,
    pub path_corridor_edges: Vec<FNavigationPortalEdge>,
    pub wants_string_pulling: bool,
    pub wants_path_corridor: bool,
    pub wants_raycast_straightening: bool,
    pub corridor_edges_generated: bool,
    pub is_dynamic: bool,
    pub is_string_pulled: bool,
}

impl Default for FNavMeshPath {
    /// Construct a default navmesh path with string pulling enabled matching UE 6 FNavMeshPath.
    fn default() -> Self {
        Self {
            base: FNavigationPath::default(),
            path_corridor: Vec::new(),
            path_corridor_cost: Vec::new(),
            custom_nav_link_ids: Vec::new(),
            path_corridor_edges: Vec::new(),
            wants_string_pulling: true,
            wants_path_corridor: false,
            wants_raycast_straightening: false,
            corridor_edges_generated: false,
            is_dynamic: false,
            is_string_pulled: false,
        }
    }
}

impl FNavMeshPath {
    /// Reset both base navigation path and polygon corridor buffers while preserving preference flags.
    pub fn reset_for_repath(&mut self) {
        self.base.reset_for_repath();
        self.path_corridor.clear();
        self.path_corridor_cost.clear();
        self.custom_nav_link_ids.clear();
        self.path_corridor_edges.clear();
        self.corridor_edges_generated = false;
        self.is_dynamic = false;
        self.is_string_pulled = false;
    }

    /// Compute total Euclidean length along string-pulled path points from `starting_point`.
    pub fn get_string_pulled_length(&self, starting_point: usize) -> f64 {
        if !self.base.is_valid() || starting_point >= self.base.path_points.len() {
            return 0.0;
        }
        self.base.path_points[starting_point..]
            .windows(2)
            .map(|w| dist(w[0].location, w[1].location))
            .sum()
    }

    /// Compute corridor length measured through portal midpoints starting at `starting_edge`.
    pub fn get_path_corridor_length(&self, starting_edge: usize) -> f64 {
        if !self.corridor_edges_generated {
            return 0.0;
        }
        if starting_edge >= self.path_corridor_edges.len() {
            return if starting_edge == 0 && self.base.path_points.len() > 1 {
                dist(
                    self.base.path_points[0].location,
                    self.base.path_points[self.base.path_points.len() - 1].location,
                )
            } else {
                0.0
            };
        }
        let mut prev_mid = self.path_corridor_edges[starting_edge].get_middle_point();
        let mut total = if starting_edge == 0 {
            dist(self.base.get_start_location(), prev_mid)
        } else {
            dist(
                prev_mid,
                self.path_corridor_edges[starting_edge - 1].get_middle_point(),
            )
        };
        for edge in &self.path_corridor_edges[(starting_edge + 1)..] {
            let cur_mid = edge.get_middle_point();
            total += dist(cur_mid, prev_mid);
            prev_mid = cur_mid;
        }
        total
    }

    /// Return true when this path's polygon corridor contains any polygon ref in `invalidated_polys`.
    pub fn contains_any_node(&self, invalidated_polys: &[u64]) -> bool {
        self.path_corridor
            .iter()
            .any(|p| invalidated_polys.contains(p))
    }
}

/// Return Euclidean distance between two 3D points.
fn dist(a: FVector, b: FVector) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}
