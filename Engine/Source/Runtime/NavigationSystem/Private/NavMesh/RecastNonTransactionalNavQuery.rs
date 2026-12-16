use crate::nav_filters_navigation_query_filter::FNavigationQueryFilter;
use crate::nav_mesh_p_impl_recast_nav_mesh::FPImplRecastNavMesh;
use ue_core::transform::FVector;

/// Thread-local non-transactional query runner over an FPImplRecastNavMesh matching UE 6 RecastNonTransactionalNavQuery.cpp.
#[derive(Debug, Default, Clone)]
pub struct FRecastNonTransactionalNavQuery {
    pub max_nodes: u32,
}

impl FRecastNonTransactionalNavQuery {
    /// Construct a query helper with an explicit search node budget.
    pub fn new(max_nodes: u32) -> Self {
        Self { max_nodes }
    }

    /// Project `point` onto the nearest walkable polygon within `extent` using `filter`.
    pub fn project_point(
        &self,
        impl_mesh: &FPImplRecastNavMesh,
        point: FVector,
        extent: FVector,
        filter: &FNavigationQueryFilter,
    ) -> Option<(u64, FVector)> {
        impl_mesh.find_nearest_poly(point, extent, filter)
    }
}
