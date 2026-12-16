use crate::movie_scene_entity_ids::{FComponentMask, FComponentTypeID};

/// ECS execution phase matching UE 6 ESystemPhase.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ESystemPhase {
    None = 0,
    Spawn = 1,
    Instantiation = 2,
    #[default]
    Evaluation = 4,
    Scheduling = 8,
    Finalization = 16,
}

/// Instance handle referencing an active root or sub sequence matching UE 6 FInstanceHandle.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FInstanceHandle {
    pub instance_id: u16,
    pub serial_number: u16,
}

impl FInstanceHandle {
    /// Return true when this handle references a live instance slot.
    pub fn is_valid(self) -> bool {
        self.serial_number != 0
    }
}

/// Component archetype query filter matching UE 6 FEntityComponentFilter.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FEntityComponentFilter {
    pub all_mask: FComponentMask,
    pub none_mask: FComponentMask,
    pub any_mask: FComponentMask,
}

impl FEntityComponentFilter {
    /// Require component `id` to be present.
    pub fn all(mut self, id: FComponentTypeID) -> Self {
        self.all_mask.set(id);
        self
    }

    /// Require component `id` to be absent.
    pub fn none(mut self, id: FComponentTypeID) -> Self {
        self.none_mask.set(id);
        self
    }

    /// Require at least one component from `any_mask` to be present.
    pub fn any(mut self, id: FComponentTypeID) -> Self {
        self.any_mask.set(id);
        self
    }

    /// Evaluate whether an entity archetype `mask` satisfies this filter.
    pub fn match_mask(&self, mask: FComponentMask) -> bool {
        if !mask.contains_all(self.all_mask) {
            return false;
        }
        if mask.contains_any(self.none_mask) {
            return false;
        }
        if self.any_mask.0 != 0 && !mask.contains_any(self.any_mask) {
            return false;
        }
        true
    }
}
