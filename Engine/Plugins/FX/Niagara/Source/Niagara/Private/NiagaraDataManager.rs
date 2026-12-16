use std::collections::BTreeMap;
use std::sync::Arc;

/// Shared data entry tracked by a Niagara data manager.
pub trait INiagaraSharedData: Send + Sync {
    /// Return whether the shared data still exists.
    fn is_valid(&self) -> bool {
        true
    }

    /// Return whether the shared data has been invalidated.
    fn is_invalidated(&self) -> bool;
}

/// Generic manager that keeps shared data alive while components reference it.
#[derive(Default)]
pub struct UNiagaraDataManager {
    component_to_shared_data: BTreeMap<u64, Vec<Arc<dyn INiagaraSharedData>>>,
    world_manager_initialized: bool,
    compute_dispatch_initialized: bool,
}

impl UNiagaraDataManager {
    /// Create an uninitialized manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the manager for one world manager and compute dispatch interface.
    pub fn init(&mut self) -> Result<(), String> {
        if self.world_manager_initialized {
            return Err("Failed to initialize Niagara data manager: already initialized".into());
        }
        self.world_manager_initialized = true;
        self.compute_dispatch_initialized = true;
        Ok(())
    }

    /// Start a frame of manager activity.
    pub fn begin_frame(&mut self) {}

    /// Drop invalid shared data and empty component entries at the end of a frame.
    pub fn end_frame(&mut self) {
        for shared_data in self.component_to_shared_data.values_mut() {
            shared_data.retain(|data| data.is_valid() && !data.is_invalidated());
        }
        self.component_to_shared_data
            .retain(|_, shared_data| !shared_data.is_empty());
    }

    /// Register a component as a reference holder of shared data.
    pub fn register_referencing_system(
        &mut self,
        component_id: u64,
        shared_data: Arc<dyn INiagaraSharedData>,
    ) -> Result<(), String> {
        if !shared_data.is_valid() {
            return Err("Failed to register referencing system: shared data is invalid".into());
        }
        let data = self
            .component_to_shared_data
            .entry(component_id)
            .or_default();
        if !data
            .iter()
            .any(|existing| Arc::ptr_eq(existing, &shared_data))
        {
            data.push(shared_data);
        }
        Ok(())
    }

    /// Remove every shared data reference owned by a finished component.
    pub fn on_referencing_system_finished(&mut self, component_id: u64) {
        self.component_to_shared_data.remove(&component_id);
    }

    /// Return the number of tracked components.
    pub fn get_num_components(&self) -> usize {
        self.component_to_shared_data.len()
    }

    /// Return the number of references tracked for one component.
    pub fn get_num_shared_data(&self, component_id: u64) -> usize {
        self.component_to_shared_data
            .get(&component_id)
            .map(|data| data.len())
            .unwrap_or(0)
    }

    /// Return whether the manager has been initialized.
    pub fn is_initialized(&self) -> bool {
        self.world_manager_initialized && self.compute_dispatch_initialized
    }
}
