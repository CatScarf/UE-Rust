/// Local frame and half sizes used by a Lumen card capture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FLumenCardOBBf {
    pub origin: [f32; 3],
    pub extent: [f32; 3],
    pub axis_x: [f32; 3],
    pub axis_y: [f32; 3],
    pub axis_z: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FLumenCardBuildData {
    pub obb: FLumenCardOBBf,
    pub axis_aligned_direction_index: u8,
}

#[derive(Debug, PartialEq)]
pub struct FMeshCardsBuildData {
    pub bounds: [[f32; 3]; 2],
    pub mostly_two_sided: bool,
    pub card_build_data: Vec<FLumenCardBuildData>,
}

#[derive(Debug, PartialEq)]
pub struct FCardRepresentationData {
    pub mesh_cards_build_data: FMeshCardsBuildData,
}
