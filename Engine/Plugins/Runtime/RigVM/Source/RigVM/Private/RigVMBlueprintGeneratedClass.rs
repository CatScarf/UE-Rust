use crate::rig_vm_graph_function_host::{FRigVMGraphFunctionStore, IRigVMGraphFunctionHost};
use crate::rig_vm_host::URigVMHost;
use crate::rig_vm_variant::FRigVMVariant;

/// Blueprint-backed RigVM generated class matching UE 6 URigVMBlueprintGeneratedClass.
#[derive(Debug, Default, Clone)]
pub struct URigVMBlueprintGeneratedClass {
    pub class_name: String,
    pub graph_function_store: FRigVMGraphFunctionStore,
    pub supported_event_names: Vec<String>,
    pub asset_variant: FRigVMVariant,
    pub default_host: URigVMHost,
}

impl IRigVMGraphFunctionHost for URigVMBlueprintGeneratedClass {
    /// Return the class's graph function store.
    fn get_rig_vm_graph_function_store(&self) -> &FRigVMGraphFunctionStore {
        &self.graph_function_store
    }

    /// Mutably return the class's graph function store.
    fn get_rig_vm_graph_function_store_mut(&mut self) -> &mut FRigVMGraphFunctionStore {
        &mut self.graph_function_store
    }
}

impl URigVMBlueprintGeneratedClass {
    /// Construct a Blueprint generated class with its default object host.
    pub fn new(class_name: impl Into<String>) -> Self {
        let name = class_name.into();
        let mut default_host = URigVMHost::new(format!("{name}_C"));
        default_host.is_blueprint_independent = false;
        Self {
            asset_variant: FRigVMVariant {
                guid: FRigVMVariant::generate_guid(&name),
                tags: Vec::new(),
            },
            class_name: name,
            graph_function_store: FRigVMGraphFunctionStore::new(),
            supported_event_names: Vec::new(),
            default_host,
        }
    }

    /// Synchronize supported event names from the class default host.
    pub fn update_supported_event_names(&mut self) {
        self.supported_event_names = self.default_host.supported_events.clone();
    }

    /// Instantiate a new host object inheriting class variables and supported events.
    pub fn instantiate_object(&self) -> URigVMHost {
        let mut instance = self.default_host.clone();
        instance.supported_events = self.supported_event_names.clone();
        instance
    }

    /// Copy class default variable values into an existing host instance.
    pub fn initialize_variables(&self, instance: &mut URigVMHost) -> bool {
        instance.variables = self.default_host.variables.clone();
        true
    }
}
