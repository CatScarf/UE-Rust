/// Named gameplay task resource identifiers used by AI tasks matching UE 6 AIResources.cpp.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EAIResource {
    #[default]
    Movement = 0,
    Logic = 1,
    Perception = 2,
}

/// Bitmask set of claimed AI gameplay task resources matching UE 6 UAIResource_Movement / UAIResource_Logic.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FAIResourceSet(pub u16);

impl FAIResourceSet {
    /// Add `resource` to this resource mask.
    pub fn add(&mut self, resource: EAIResource) {
        self.0 |= 1u16 << (resource as u8);
    }

    /// Return true when `resource` is present in this mask.
    pub fn contains(self, resource: EAIResource) -> bool {
        (self.0 & (1u16 << (resource as u8))) != 0
    }

    /// Return true when `self` overlaps any resource in `other`.
    pub fn overlaps(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}
