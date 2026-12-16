use crate::navigation_system_types::FNavBox;

/// Intermediate Recast build debug buffers (heightfield, contour, polymesh stats) matching UE 6 FRecastInternalDebugData.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRecastInternalDebugData {
    pub tile_x: i32,
    pub tile_y: i32,
    pub tile_layer: i32,
    pub bounds: FNavBox,
    pub triangle_count: u32,
    pub poly_count: u32,
    pub region_count: u32,
    pub build_time_ms: f32,
}

impl FRecastInternalDebugData {
    /// Reset recorded debug statistics for tile reuse.
    pub fn reset(&mut self) {
        self.triangle_count = 0;
        self.poly_count = 0;
        self.region_count = 0;
        self.build_time_ms = 0.0;
    }
}
