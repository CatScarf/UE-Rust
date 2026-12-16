/// Whether a collision visitor should continue iterating.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ECollisionVisitorResult {
    Stop,
    Continue,
}

/// Flags controlling which collision constraints are visited.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ECollisionVisitorFlags(pub u8);

impl ECollisionVisitorFlags {
    /// Visit active awake collisions.
    pub const VISIT_ACTIVE_AWAKE: u8 = 0;
    /// Visit sleeping collision pairs.
    pub const VISIT_SLEEPING: u8 = 1 << 1;
    /// Visit disabled or inactive collisions.
    pub const VISIT_DISABLED: u8 = 1 << 2;
    /// Visit expired collision containers.
    pub const VISIT_EXPIRED: u8 = 1 << 3;
    /// Default visit selection.
    pub const VISIT_DEFAULT: u8 = Self::VISIT_ACTIVE_AWAKE | Self::VISIT_SLEEPING;
    /// Visit all current collisions.
    pub const VISIT_ALL_CURRENT: u8 = Self::VISIT_DEFAULT | Self::VISIT_DISABLED;
    /// Visit all current and expired collisions.
    pub const VISIT_ALL_CURRENT_AND_EXPIRED: u8 = Self::VISIT_ALL_CURRENT | Self::VISIT_EXPIRED;

    /// Return the raw flag bits.
    pub fn bits(self) -> u8 {
        self.0
    }

    /// Report whether all flags in the mask are present.
    pub fn contains(self, mask: u8) -> bool {
        self.0 & mask == mask
    }

    /// Combine two flag sets.
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}
