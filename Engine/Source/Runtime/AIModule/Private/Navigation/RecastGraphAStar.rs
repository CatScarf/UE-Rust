use navigation_system::nav_filters_navigation_query_filter::FNavigationQueryFilter;
use navigation_system::nav_mesh_p_impl_recast_nav_mesh::FPImplRecastNavMesh;
use ue_core::transform::FVector;

/// Recast polygon-graph A* search wrapper matching UE 6 FRecastGraphAStar.
pub struct FRecastGraphAStar<'a> {
    pub nav_mesh: &'a FPImplRecastNavMesh,
    pub filter: FNavigationQueryFilter,
    pub heuristic_scale: f64,
}

impl<'a> FRecastGraphAStar<'a> {
    /// Construct a Recast A* solver bound to `nav_mesh` and `filter`.
    pub fn new(nav_mesh: &'a FPImplRecastNavMesh, filter: FNavigationQueryFilter) -> Self {
        Self {
            nav_mesh,
            filter,
            heuristic_scale: 0.999,
        }
    }

    /// Find a polygon corridor from `start` to `end`, returning the ordered polygon reference chain.
    pub fn find_corridor(&self, start: FVector, end: FVector) -> Option<Vec<u64>> {
        self.nav_mesh
            .find_path(start, end, [200.0, 200.0, 500.0], &self.filter, f64::MAX)
            .map(|p| p.path_corridor)
    }
}
