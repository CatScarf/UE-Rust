use crate::movie_scene_entity_ids::FComponentTypeID;

/// Read/write access mode for ECS task component declarations matching UE 6 FComponentAccess.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EComponentAccessMode {
    Read = 0,
    Write = 1,
}

/// Component accessor binding descriptor matching UE 6 TRead / TWrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FComponentAccessor {
    pub component_id: FComponentTypeID,
    pub mode: EComponentAccessMode,
    pub optional: bool,
}

impl FComponentAccessor {
    /// Create a required read accessor for `component_id`.
    pub fn read(component_id: FComponentTypeID) -> Self {
        Self {
            component_id,
            mode: EComponentAccessMode::Read,
            optional: false,
        }
    }

    /// Create a required write accessor for `component_id`.
    pub fn write(component_id: FComponentTypeID) -> Self {
        Self {
            component_id,
            mode: EComponentAccessMode::Write,
            optional: false,
        }
    }
}
