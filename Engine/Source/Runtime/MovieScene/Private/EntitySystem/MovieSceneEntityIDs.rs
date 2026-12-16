/// Compact ECS entity handle matching UE 6 FMovieSceneEntityID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FMovieSceneEntityID(pub u32);

impl FMovieSceneEntityID {
    pub const INVALID: Self = Self(0);

    /// Return true when this entity ID is non-zero.
    pub fn is_valid(self) -> bool {
        self.0 != 0
    }
}

/// Compact ECS component type ID matching UE 6 FComponentTypeID.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FComponentTypeID(pub u16);

impl FComponentTypeID {
    pub const INVALID: Self = Self(u16::MAX);

    /// Return true when this component type ID is valid.
    pub fn is_valid(self) -> bool {
        self.0 != u16::MAX
    }
}

/// Bitmask over component type IDs (up to 128 components) matching UE 6 FComponentMask.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FComponentMask(pub u128);

impl FComponentMask {
    /// Set bit corresponding to `id`.
    pub fn set(&mut self, id: FComponentTypeID) {
        if (id.0 as u32) < 128 {
            self.0 |= 1u128 << id.0;
        }
    }

    /// Clear bit corresponding to `id`.
    pub fn reset(&mut self, id: FComponentTypeID) {
        if (id.0 as u32) < 128 {
            self.0 &= !(1u128 << id.0);
        }
    }

    /// Return true when bit `id` is set.
    pub fn contains(self, id: FComponentTypeID) -> bool {
        (id.0 as u32) < 128 && (self.0 & (1u128 << id.0)) != 0
    }

    /// Return true when every bit in `other` is set in `self`.
    pub fn contains_all(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    /// Return true when any bit in `other` is set in `self`.
    pub fn contains_any(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}
