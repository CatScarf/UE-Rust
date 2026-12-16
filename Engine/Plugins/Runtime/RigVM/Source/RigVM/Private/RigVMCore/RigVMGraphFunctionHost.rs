use crate::rig_vm_external_variable::FRigVMExternalVariable;
use crate::rig_vm_graph_function_definition::{
    FRigVMFunctionCompilationData, FRigVMGraphFunctionData, FRigVMGraphFunctionHeader,
    FRigVMGraphFunctionIdentifier,
};
use std::collections::BTreeMap;

/// Interface for assets or classes hosting RigVM graph functions matching IRigVMGraphFunctionHost.
pub trait IRigVMGraphFunctionHost {
    /// Return an immutable reference to the hosted graph function store.
    fn get_rig_vm_graph_function_store(&self) -> &FRigVMGraphFunctionStore;

    /// Return a mutable reference to the hosted graph function store.
    fn get_rig_vm_graph_function_store_mut(&mut self) -> &mut FRigVMGraphFunctionStore;
}

/// Public/private graph function catalog matching UE 6 FRigVMGraphFunctionStore.
#[derive(Debug, Default, Clone)]
pub struct FRigVMGraphFunctionStore {
    pub public_functions: Vec<FRigVMGraphFunctionData>,
    pub private_functions: Vec<FRigVMGraphFunctionData>,
}

impl FRigVMGraphFunctionStore {
    /// Create an empty graph function store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Find a graph function by identifier, returning the data and whether it is public.
    pub fn find_function(
        &self,
        id: &FRigVMGraphFunctionIdentifier,
    ) -> Option<(&FRigVMGraphFunctionData, bool)> {
        if let Some(f) = self
            .public_functions
            .iter()
            .find(|f| f.header.library_pointer == *id)
        {
            return Some((f, true));
        }
        self.private_functions
            .iter()
            .find(|f| f.header.library_pointer == *id)
            .map(|f| (f, false))
    }

    /// Mutably find a graph function by identifier, returning the data and public flag.
    pub fn find_function_mut(
        &mut self,
        id: &FRigVMGraphFunctionIdentifier,
    ) -> Option<(&mut FRigVMGraphFunctionData, bool)> {
        if let Some(f) = self
            .public_functions
            .iter_mut()
            .find(|f| f.header.library_pointer == *id)
        {
            return Some((f, true));
        }
        self.private_functions
            .iter_mut()
            .find(|f| f.header.library_pointer == *id)
            .map(|f| (f, false))
    }

    /// Find a graph function by short function name across public then private lists.
    pub fn find_function_by_name(&self, name: &str) -> Option<(&FRigVMGraphFunctionData, bool)> {
        if let Some(f) = self.public_functions.iter().find(|f| f.header.name == name) {
            return Some((f, true));
        }
        self.private_functions
            .iter()
            .find(|f| f.header.name == name)
            .map(|f| (f, false))
    }

    /// Return true when a function with the given identifier exists in either list.
    pub fn contains_function(&self, id: &FRigVMGraphFunctionIdentifier) -> bool {
        self.find_function(id).is_some()
    }

    /// Return true when the function exists and is exposed publicly.
    pub fn is_function_public(&self, id: &FRigVMGraphFunctionIdentifier) -> bool {
        self.find_function(id).is_some_and(|(_, is_pub)| is_pub)
    }

    /// Add a new graph function entry or return the existing one if already registered.
    pub fn add_function(
        &mut self,
        header: FRigVMGraphFunctionHeader,
        is_public: bool,
    ) -> &mut FRigVMGraphFunctionData {
        let id = header.library_pointer.clone();
        if self.contains_function(&id) {
            self.mark_function_as_public(&id, is_public);
            let idx = if is_public {
                self.public_functions
                    .iter()
                    .position(|f| f.header.library_pointer == id)
                    .unwrap_or(0)
            } else {
                self.private_functions
                    .iter()
                    .position(|f| f.header.library_pointer == id)
                    .unwrap_or(0)
            };
            return if is_public {
                &mut self.public_functions[idx]
            } else {
                &mut self.private_functions[idx]
            };
        }
        let target = if is_public {
            &mut self.public_functions
        } else {
            &mut self.private_functions
        };
        target.push(FRigVMGraphFunctionData {
            header,
            ..FRigVMGraphFunctionData::default()
        });
        let last = target.len() - 1;
        &mut target[last]
    }

    /// Remove a function by identifier and return whether it was public.
    pub fn remove_function(&mut self, id: &FRigVMGraphFunctionIdentifier) -> Option<bool> {
        if let Some(pos) = self
            .public_functions
            .iter()
            .position(|f| f.header.library_pointer == *id)
        {
            self.public_functions.remove(pos);
            return Some(true);
        }
        if let Some(pos) = self
            .private_functions
            .iter()
            .position(|f| f.header.library_pointer == *id)
        {
            self.private_functions.remove(pos);
            return Some(false);
        }
        None
    }

    /// Move an existing function between public and private visibility lists.
    pub fn mark_function_as_public(
        &mut self,
        id: &FRigVMGraphFunctionIdentifier,
        is_public: bool,
    ) -> bool {
        if is_public {
            if let Some(pos) = self
                .private_functions
                .iter()
                .position(|f| f.header.library_pointer == *id)
            {
                let item = self.private_functions.remove(pos);
                self.public_functions.push(item);
                return true;
            }
        } else if let Some(pos) = self
            .public_functions
            .iter()
            .position(|f| f.header.library_pointer == *id)
        {
            let item = self.public_functions.remove(pos);
            self.private_functions.push(item);
            return true;
        }
        false
    }

    /// Replace the interface header of an existing graph function.
    pub fn update_function_interface(
        &mut self,
        header: FRigVMGraphFunctionHeader,
    ) -> Option<&mut FRigVMGraphFunctionData> {
        let (data, _) = self.find_function_mut(&header.library_pointer)?;
        data.header = header;
        Some(data)
    }

    /// Update the dependency hash map for an existing graph function.
    pub fn update_dependencies(
        &mut self,
        id: &FRigVMGraphFunctionIdentifier,
        dependencies: BTreeMap<FRigVMGraphFunctionIdentifier, u32>,
    ) -> bool {
        let Some((data, _)) = self.find_function_mut(id) else {
            return false;
        };
        data.header.dependencies = dependencies;
        true
    }

    /// Update external variables referenced by an existing graph function.
    pub fn update_external_variables(
        &mut self,
        id: &FRigVMGraphFunctionIdentifier,
        external_variables: Vec<FRigVMExternalVariable>,
    ) -> bool {
        let Some((data, _)) = self.find_function_mut(id) else {
            return false;
        };
        data.header.external_variables = external_variables;
        true
    }

    /// Store compiled bytecode and metadata on an existing graph function.
    pub fn update_function_compilation_data(
        &mut self,
        id: &FRigVMGraphFunctionIdentifier,
        compilation_data: FRigVMFunctionCompilationData,
    ) -> bool {
        let Some((data, _)) = self.find_function_mut(id) else {
            return false;
        };
        data.compilation_data = compilation_data;
        true
    }

    /// Clear compiled data for a single graph function.
    pub fn remove_function_compilation_data(&mut self, id: &FRigVMGraphFunctionIdentifier) -> bool {
        let Some((data, _)) = self.find_function_mut(id) else {
            return false;
        };
        data.clear_compilation_data();
        true
    }

    /// Clear compiled data across all public and private graph functions.
    pub fn remove_all_compilation_data(&mut self) -> bool {
        let mut cleared = false;
        for f in self
            .public_functions
            .iter_mut()
            .chain(self.private_functions.iter_mut())
        {
            if f.compilation_data.is_valid() {
                f.clear_compilation_data();
                cleared = true;
            }
        }
        cleared
    }
}
