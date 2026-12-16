use std::collections::BTreeMap;

/// Parameter collection instance binding tracker used by `FNiagaraParameterCollectionResolver`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FResolvedParameterCollectionInstance {
    pub instance_id: u64,
    pub collection_name: String,
    pub bound_destinations: Vec<u64>,
}

impl FResolvedParameterCollectionInstance {
    /// Bind destination store ID if not already bound.
    pub fn bind(&mut self, destination_store_id: u64) {
        if !self.bound_destinations.contains(&destination_store_id) {
            self.bound_destinations.push(destination_store_id);
        }
    }

    /// Unbind destination store ID.
    pub fn unbind(&mut self, destination_store_id: u64) {
        self.bound_destinations
            .retain(|&id| id != destination_store_id);
    }
}

/// Hierarchical NPC override lookup matching UE `FNiagaraParameterCollectionResolver`.
/// Resolution priority: Component override -> System override -> WorldManager default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParameterCollectionResolver {
    pub system_name: String,
    pub component_overrides: BTreeMap<String, u64>,
    pub system_overrides: BTreeMap<String, u64>,
    pub world_manager_instances: BTreeMap<String, u64>,
    pub instances: BTreeMap<u64, FResolvedParameterCollectionInstance>,
    pub missing_collection_errors: u32,
    pub missing_instance_errors: u32,
}

impl FNiagaraParameterCollectionResolver {
    /// Resolve collection instance ID with priority Component -> System -> WorldManager (`ResolveInstance`).
    pub fn resolve_instance_id(&self, collection_name: &str) -> Option<u64> {
        self.component_overrides
            .get(collection_name)
            .or_else(|| self.system_overrides.get(collection_name))
            .or_else(|| self.world_manager_instances.get(collection_name))
            .copied()
    }

    /// Bind resolved instances for all `parameter_collections` to `destination_store_id` (`BindCollections`).
    pub fn bind_collections(
        &mut self,
        parameter_collections: &[Option<&str>],
        destination_store_id: u64,
    ) {
        for collection_opt in parameter_collections {
            let Some(collection_name) = collection_opt else {
                self.missing_collection_errors += 1;
                continue;
            };
            if let Some(inst_id) = self.resolve_instance_id(collection_name)
                && let Some(inst) = self.instances.get_mut(&inst_id)
            {
                inst.bind(destination_store_id);
            } else {
                self.missing_instance_errors += 1;
            }
        }
    }

    /// Unbind resolved instances for all `parameter_collections` from `destination_store_id` (`UnbindCollections`).
    pub fn unbind_collections(
        &mut self,
        parameter_collections: &[Option<&str>],
        destination_store_id: u64,
    ) {
        for collection_opt in parameter_collections {
            if let Some(collection_name) = collection_opt
                && let Some(inst_id) = self.resolve_instance_id(collection_name)
                && let Some(inst) = self.instances.get_mut(&inst_id)
            {
                inst.unbind(destination_store_id);
            }
        }
    }
}
