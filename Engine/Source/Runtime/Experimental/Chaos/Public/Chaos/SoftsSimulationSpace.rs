/// Coordinate space used to simulate soft bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum EChaosSoftsSimulationSpace {
    WorldSpace = 0,
    ComponentSpace = 1,
    ReferenceBoneSpace = 2,
}

/// Coordinate space used for local soft-body damping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum EChaosSoftsLocalDampingSpace {
    CenterOfMass = 0,
    ReferenceBoneSpace = 1,
}
