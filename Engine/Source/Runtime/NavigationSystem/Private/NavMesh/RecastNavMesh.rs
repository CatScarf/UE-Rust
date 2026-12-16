use crate::nav_filters_navigation_query_filter::FNavigationQueryFilter;
use crate::nav_mesh_nav_mesh_path::FNavMeshPath;
use crate::nav_mesh_p_impl_recast_nav_mesh::FPImplRecastNavMesh;
use crate::navigation_data::ANavigationData;
use ue_core::transform::FVector;

/// Recast navmesh actor exposing tile sizing, clamping, and Detour queries matching UE 6 ARecastNavMesh.
#[derive(Debug, Clone)]
pub struct ARecastNavMesh {
    pub base: ANavigationData,
    pub tile_size_uu: f32,
    pub cell_size: f32,
    pub cell_height: f32,
    pub agent_radius: f32,
    pub agent_height: f32,
    pub agent_max_slope: f32,
    pub agent_max_step_height: f32,
    pub min_region_area: f32,
    pub merge_region_size: f32,
    pub max_simplification_error: f32,
    pub tile_pool_size: i32,
    pub fixed_tile_pool_size: bool,
    pub heuristic_scale: f32,
    pub recast_impl: FPImplRecastNavMesh,
}

impl Default for ARecastNavMesh {
    /// Construct an ARecastNavMesh with UE 6 default Recast voxelization parameters.
    fn default() -> Self {
        Self {
            base: ANavigationData::default(),
            tile_size_uu: 1000.0,
            cell_size: 19.0,
            cell_height: 10.0,
            agent_radius: 34.0,
            agent_height: 144.0,
            agent_max_slope: 44.0,
            agent_max_step_height: 35.0,
            min_region_area: 0.0,
            merge_region_size: 400.0,
            max_simplification_error: 1.3,
            tile_pool_size: 1024,
            fixed_tile_pool_size: false,
            heuristic_scale: 0.999,
            recast_impl: FPImplRecastNavMesh::default(),
        }
    }
}

impl ARecastNavMesh {
    pub const RECAST_MIN_TILE_SIZE: f32 = 300.0;
    pub const ARBITRARY_MIN_TILE_SIZE_VOXELS: f32 = 16.0;
    pub const ARBITRARY_MAX_TILE_SIZE_VOXELS: f32 = 1024.0;
    pub const ARBITRARY_MIN_TILE_SIZE_AGENT_RADIUS: f32 = 4.0;
    pub const ARBITRARY_MIN_CELL_SIZE: f32 = 1.0;
    pub const ARBITRARY_MAX_CELL_SIZE: f32 = 1024.0;

    /// Clamp cell size to `[1.0, 1024.0]` matching UE 6 GetClampedCellSize.
    pub fn get_clamped_cell_size(cell_size: f32) -> f32 {
        cell_size.clamp(Self::ARBITRARY_MIN_CELL_SIZE, Self::ARBITRARY_MAX_CELL_SIZE)
    }

    /// Clamp tile size in Unreal Units matching UE 6 GetClampedTileSizeUU.
    pub fn get_clamped_tile_size_uu(tile_size_uu: f32, cell_size: f32, agent_radius: f32) -> f32 {
        let min_tile = Self::RECAST_MIN_TILE_SIZE
            .max(cell_size * Self::ARBITRARY_MIN_TILE_SIZE_VOXELS)
            .max(agent_radius * Self::ARBITRARY_MIN_TILE_SIZE_AGENT_RADIUS);
        let max_tile =
            Self::RECAST_MIN_TILE_SIZE.max(cell_size * Self::ARBITRARY_MAX_TILE_SIZE_VOXELS);
        tile_size_uu.clamp(min_tile, max_tile)
    }

    /// Convert a world location into integer Recast tile coordinates `(tx, ty)`.
    pub fn get_nav_mesh_tile_xy(&self, location: FVector) -> (i32, i32) {
        let ts = f64::from(self.tile_size_uu.max(1.0));
        (
            (location[0] / ts).floor() as i32,
            (location[1] / ts).floor() as i32,
        )
    }

    /// Execute a polygon-corridor path query on the backing Detour implementation.
    pub fn find_path(
        &self,
        start: FVector,
        end: FVector,
        filter: Option<&FNavigationQueryFilter>,
        cost_limit: f64,
    ) -> Option<FNavMeshPath> {
        let use_filter = filter.unwrap_or(&self.base.default_query_filter);
        self.recast_impl
            .find_path(start, end, [200.0, 200.0, 500.0], use_filter, cost_limit)
    }
}
