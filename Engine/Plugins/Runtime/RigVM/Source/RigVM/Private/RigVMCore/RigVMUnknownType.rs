/// Wildcard placeholder type matching UE 6 FRigVMUnknownType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FRigVMUnknownType {
    hash: u32,
}

impl FRigVMUnknownType {
    /// Construct a zero-initialized unknown wildcard type.
    pub const fn new() -> Self {
        Self { hash: 0 }
    }

    /// Return the internal hash field stored on the unknown type.
    pub const fn hash(&self) -> u32 {
        self.hash
    }

    /// Return the static C++ struct name used for wildcard pins.
    pub const fn static_struct_name() -> &'static str {
        "FRigVMUnknownType"
    }
}
