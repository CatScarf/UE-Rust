use crate::rig_vm_registry::FRigVMRegistryNoLock;

/// Non-owning read handle into an FRigVMRegistryNoLock matching UE 6 FRigVMRegistryHandle.
#[derive(Debug)]
pub struct FRigVMRegistryHandle<'a> {
    registry: Option<&'a FRigVMRegistryNoLock>,
}

impl<'a> FRigVMRegistryHandle<'a> {
    /// Construct an unbound null registry handle.
    pub const fn empty() -> Self {
        Self { registry: None }
    }

    /// Construct a handle bound to a live unlocked registry reference.
    pub const fn new(registry: &'a FRigVMRegistryNoLock) -> Self {
        Self {
            registry: Some(registry),
        }
    }

    /// Return true when this handle points to a live registry.
    pub const fn is_valid(&self) -> bool {
        self.registry.is_some()
    }

    /// Return the underlying unlocked registry reference, if valid.
    pub const fn get_registry(&self) -> Option<&'a FRigVMRegistryNoLock> {
        self.registry
    }
}

/// Scoped handle pairing a registry reference with lock enable state matching FRigVMRegistryHandleLock.
#[derive(Debug)]
pub struct FRigVMRegistryHandleLock<'a> {
    handle: FRigVMRegistryHandle<'a>,
    lock_enabled: bool,
}

impl<'a> FRigVMRegistryHandleLock<'a> {
    /// Construct a scoped registry handle lock record.
    pub const fn new(registry: &'a FRigVMRegistryNoLock, lock_enabled: bool) -> Self {
        Self {
            handle: FRigVMRegistryHandle::new(registry),
            lock_enabled,
        }
    }

    /// Return true when the underlying registry handle is valid.
    pub const fn is_valid(&self) -> bool {
        self.handle.is_valid()
    }

    /// Return whether locking was enabled for this handle scope.
    pub const fn is_lock_enabled(&self) -> bool {
        self.lock_enabled
    }

    /// Return the underlying unlocked registry reference.
    pub const fn get_registry(&self) -> Option<&'a FRigVMRegistryNoLock> {
        self.handle.get_registry()
    }
}
