/// Compact blackboard key handle matching UE 6 FBlackboard::FKey (`uint16`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct FBlackboardKey(pub u16);

impl Default for FBlackboardKey {
    /// Default blackboard key is invalid (`u16::MAX`).
    fn default() -> Self {
        Self::INVALID
    }
}

impl FBlackboardKey {
    pub const INVALID: Self = Self(u16::MAX);

    /// Return true when this key handle is valid.
    pub fn is_valid(self) -> bool {
        self.0 != u16::MAX
    }
}
