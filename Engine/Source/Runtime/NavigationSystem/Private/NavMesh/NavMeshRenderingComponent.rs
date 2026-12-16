use crate::navigation_system_types::FNavBox;

/// Debug draw flags for navmesh visualization matching UE 6 UNavMeshRenderingComponent.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct UNavMeshRenderingComponent {
    pub draw_nav_mesh: bool,
    pub draw_poly_edges: bool,
    pub draw_filled_polys: bool,
    pub draw_tile_bounds: bool,
    pub draw_path_colliding_geometry: bool,
    pub draw_tile_labels: bool,
    pub draw_polygon_labels: bool,
    pub draw_offset: f32,
    pub bounds: FNavBox,
}

impl UNavMeshRenderingComponent {
    /// Enable standard navmesh visualization with default UE 6 vertical lift `10.0`.
    pub fn with_defaults() -> Self {
        Self {
            draw_nav_mesh: true,
            draw_poly_edges: true,
            draw_filled_polys: true,
            draw_offset: 10.0,
            ..Self::default()
        }
    }
}
