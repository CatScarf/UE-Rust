use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

/// One field of a generated nativized struct checked against a live struct asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMNativizedStructField {
    pub name: String,
    pub offset: i32,
    pub cpp_type: String,
}

/// One enumerator of a generated nativized enum checked against a live enum asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMNativizedEnumEnumerator {
    pub name: String,
    pub value: i64,
}

static NATIVIZED_CLASS_MAP: OnceLock<RwLock<BTreeMap<u32, String>>> = OnceLock::new();

/// Access the process-wide nativized VM hash-to-class registry.
fn nativized_class_map() -> &'static RwLock<BTreeMap<u32, String>> {
    NATIVIZED_CLASS_MAP.get_or_init(|| RwLock::new(BTreeMap::new()))
}

/// Nativized RigVM execution subclass matching UE 6 URigVMNativized.
#[derive(Debug, Default, Clone)]
pub struct URigVMNativized {
    pub vm_hash: u32,
    pub class_name: String,
    pub entry_names: Vec<String>,
    pub function_names: Vec<String>,
    pending_localized_registry: Option<String>,
    applied_localized_registry: Option<String>,
    initialized: bool,
}

impl URigVMNativized {
    /// Construct a nativized VM instance bound to a VM hash and class name.
    pub fn new(vm_hash: u32, class_name: impl Into<String>) -> Self {
        Self {
            vm_hash,
            class_name: class_name.into(),
            entry_names: Vec::new(),
            function_names: Vec::new(),
            pending_localized_registry: None,
            applied_localized_registry: None,
            initialized: false,
        }
    }

    /// Return true for nativized VM instances.
    pub const fn is_nativized(&self) -> bool {
        true
    }

    /// Register a nativized class name for a VM hash.
    pub fn register_class_for_hash(
        vm_hash: u32,
        class_name: impl Into<String>,
    ) -> Result<(), String> {
        let mut guard = nativized_class_map()
            .write()
            .map_err(|_| "Nativized class map lock poisoned".to_string())?;
        guard.insert(vm_hash, class_name.into());
        Ok(())
    }

    /// Look up the nativized class name registered for a VM hash.
    pub fn find_class_for_hash(vm_hash: u32) -> Result<Option<String>, String> {
        let guard = nativized_class_map()
            .read()
            .map_err(|_| "Nativized class map lock poisoned".to_string())?;
        Ok(guard.get(&vm_hash).cloned())
    }

    /// Compare generated struct layout (size, alignment, field names/offsets/types) against asset layout.
    pub fn validate_user_defined_struct_layout(
        generated_size: i32,
        generated_alignment: i32,
        generated_fields: &[FRigVMNativizedStructField],
        asset_size: i32,
        asset_alignment: i32,
        asset_fields: &[FRigVMNativizedStructField],
    ) -> bool {
        generated_size == asset_size
            && generated_alignment == asset_alignment
            && generated_fields == asset_fields
    }

    /// Compare generated enum layout (byte size and enumerator names + values) against asset layout.
    pub fn validate_user_defined_enum_layout(
        generated_size: i32,
        generated_enumerators: &[FRigVMNativizedEnumEnumerator],
        asset_size: i32,
        asset_enumerators: &[FRigVMNativizedEnumEnumerator],
    ) -> bool {
        generated_size == asset_size && generated_enumerators == asset_enumerators
    }

    /// Store a serialized localized registry string for deferred application after package load.
    pub fn set_localized_registry_from_string_deferred(&mut self, data: impl Into<String>) {
        self.pending_localized_registry = Some(data.into());
    }

    /// Apply any pending deferred localized registry payload once.
    pub fn apply_pending_localized_registry(&mut self) -> bool {
        if let Some(data) = self.pending_localized_registry.take() {
            self.applied_localized_registry = Some(data);
            true
        } else {
            false
        }
    }

    /// Return the applied localized registry string, if any.
    pub fn applied_localized_registry(&self) -> Option<&str> {
        self.applied_localized_registry.as_deref()
    }

    /// Initialize this nativized VM and apply any pending localized registry.
    pub fn initialize(&mut self) -> bool {
        self.apply_pending_localized_registry();
        self.initialized = true;
        true
    }

    /// Return true when entry_name is declared in this nativized VM.
    pub fn contains_entry(&self, entry_name: &str) -> bool {
        self.find_entry(entry_name).is_some()
    }

    /// Return the index of entry_name, if present.
    pub fn find_entry(&self, entry_name: &str) -> Option<usize> {
        self.entry_names.iter().position(|e| e == entry_name)
    }
}
