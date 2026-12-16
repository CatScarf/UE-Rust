use ue_core::transform::FVector;

/// Editor viewport hover inspection result for a navmesh polygon matching UE 6 NavMeshHoverInspector.cpp.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavMeshHoverInfo {
    pub poly_ref: u64,
    pub tile_x: i32,
    pub tile_y: i32,
    pub tile_layer: i32,
    pub area_id: u8,
    pub flags: u16,
    pub hit_location: FVector,
}

/// Inspector state tracking hovered navmesh polygon metadata matching UE 6 FNavMeshHoverInspector.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FNavMeshHoverInspector {
    pub enabled: bool,
    pub last_hover: Option<FNavMeshHoverInfo>,
}

impl FNavMeshHoverInspector {
    /// Clear the currently hovered navmesh polygon info.
    pub fn clear(&mut self) {
        self.last_hover = None;
    }
}
