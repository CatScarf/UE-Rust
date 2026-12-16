/// Soft reference to a Niagara system asset managed by `FNiagaraSystemCollectionData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FSoftNiagaraSystemRef {
    pub asset_path: String,
    pub loaded: bool,
}

/// Async/sync Niagara system collection loader matching UE `FNiagaraSystemCollectionData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSystemCollectionData {
    pub systems: Vec<FSoftNiagaraSystemRef>,
    pub systems_internal: Vec<String>,
    pub async_load_pending: bool,
    pub async_load_requests_count: u32,
    pub sync_load_calls: u32,
    pub cancelled_handle_count: u32,
}

impl FNiagaraSystemCollectionData {
    /// Initialize collection from soft references when empty (`InitFromArray`).
    pub fn init_from_array(&mut self, in_systems: Vec<FSoftNiagaraSystemRef>) -> bool {
        if !self.systems.is_empty() {
            return false;
        }
        self.systems = in_systems;
        true
    }

    /// Resolve and return loaded system paths, waiting on async or falling back to sync (`GetSystems`).
    pub fn get_systems(&mut self, is_dedicated_server: bool) -> &[String] {
        if self.async_load_pending {
            self.complete_async_load();
        } else if self.systems.len() != self.systems_internal.len() {
            self.load_synchronous(is_dedicated_server);
        }
        &self.systems_internal
    }

    /// Request asynchronous streamable load on clients, falling back to sync when uninitialized (`LoadAsync`).
    pub fn load_async(&mut self, is_dedicated_server: bool, asset_manager_initialized: bool) {
        if is_dedicated_server {
            return;
        }
        let has_pending = self.systems.iter().any(|s| !s.loaded);
        if has_pending {
            if asset_manager_initialized {
                self.async_load_pending = true;
                self.async_load_requests_count += 1;
            } else {
                self.load_synchronous(is_dedicated_server);
            }
        } else {
            self.post_load_systems();
        }
    }

    /// Synchronously load all pending systems on non-dedicated servers (`LoadSynchronous`).
    pub fn load_synchronous(&mut self, is_dedicated_server: bool) {
        if is_dedicated_server {
            return;
        }
        self.sync_load_calls += 1;
        for sys in &mut self.systems {
            if !sys.loaded {
                sys.loaded = true;
            }
        }
        self.post_load_systems();
    }

    /// Complete an in-flight async load and populate `systems_internal`.
    pub fn complete_async_load(&mut self) {
        for sys in &mut self.systems {
            sys.loaded = true;
        }
        self.post_load_systems();
    }

    /// Cancel any active async handle and clear cached loaded systems (`Release`).
    pub fn release(&mut self) {
        if self.async_load_pending {
            self.cancelled_handle_count += 1;
            self.async_load_pending = false;
        }
        self.systems_internal.clear();
    }

    /// Populate `systems_internal` from loaded soft references (`PostLoadSystems`).
    pub fn post_load_systems(&mut self) {
        self.systems_internal.clear();
        self.systems_internal.reserve(self.systems.len());
        for sys in &self.systems {
            if sys.loaded {
                self.systems_internal.push(sys.asset_path.clone());
            }
        }
        self.async_load_pending = false;
    }
}

/// Asset wrapper matching UE `UNiagaraSystemCollection`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraSystemCollection {
    pub load_immediately: bool,
    pub system_collection: FNiagaraSystemCollectionData,
}

impl UNiagaraSystemCollection {
    /// Trigger async load during `PostLoad` when `load_immediately` is true.
    pub fn post_load(&mut self, is_dedicated_server: bool, asset_manager_initialized: bool) {
        if self.load_immediately {
            self.system_collection
                .load_async(is_dedicated_server, asset_manager_initialized);
        }
    }
}
