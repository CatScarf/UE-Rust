use std::sync::atomic::{AtomicBool, Ordering};

/// Log category name matching UE 6 LogRigVM.
pub const LOG_RIG_VM_CATEGORY: &str = "LogRigVM";

/// Custom object version GUID matching FRigVMObjectVersion::GUID.
pub const RIG_VM_OBJECT_VERSION_GUID: [u32; 4] = [0xDC49959B, 0x53C04DE7, 0x9156EA88, 0x5E7C5D39];

/// Custom object version friendly name matching Dev-RigVM.
pub const RIG_VM_OBJECT_VERSION_NAME: &str = "Dev-RigVM";

static CVAR_RIG_VM_ENABLE_UOBJECTS: AtomicBool = AtomicBool::new(true);
static CVAR_RIG_VM_ENABLE_UINTERFACES: AtomicBool = AtomicBool::new(true);

/// Return whether UObject properties are currently enabled in RigVM.
pub fn supports_uobjects() -> bool {
    CVAR_RIG_VM_ENABLE_UOBJECTS.load(Ordering::Relaxed)
}

/// Update the RigVM.UObjectSupport toggle and return the previous value.
pub fn set_uobject_support(enabled: bool) -> bool {
    CVAR_RIG_VM_ENABLE_UOBJECTS.swap(enabled, Ordering::Relaxed)
}

/// Return whether UInterface properties are currently enabled in RigVM.
pub fn supports_uinterfaces() -> bool {
    CVAR_RIG_VM_ENABLE_UINTERFACES.load(Ordering::Relaxed)
}

/// Update the RigVM.UInterfaceSupport toggle and return the previous value.
pub fn set_uinterface_support(enabled: bool) -> bool {
    CVAR_RIG_VM_ENABLE_UINTERFACES.swap(enabled, Ordering::Relaxed)
}

/// Runtime module lifecycle controller matching UE 6 FRigVMModule.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMModule {
    started: bool,
    trace_extension_registered: bool,
    property_layout_registered: bool,
}

impl FRigVMModule {
    /// Create a new RigVM module instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize RigVM module registrations on startup.
    pub fn startup_module(&mut self) {
        self.started = true;
        self.property_layout_registered = true;
        self.trace_extension_registered = true;
    }

    /// Unregister RigVM module integrations on shutdown.
    pub fn shutdown_module(&mut self) {
        self.property_layout_registered = false;
        self.trace_extension_registered = false;
        self.started = false;
    }

    /// Return true while the RigVM module is active.
    pub fn is_started(&self) -> bool {
        self.started
    }

    /// Return true when the RigVM trace modular feature is registered.
    pub fn is_trace_extension_registered(&self) -> bool {
        self.trace_extension_registered
    }

    /// Return true when the memory storage property layout is registered.
    pub fn is_property_layout_registered(&self) -> bool {
        self.property_layout_registered
    }
}
