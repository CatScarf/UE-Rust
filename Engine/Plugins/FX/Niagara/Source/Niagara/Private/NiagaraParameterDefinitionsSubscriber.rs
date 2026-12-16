use hashbrown::{HashMap, HashSet};

/// Name-matching progress state matching `ENiagaraParameterDefinitionNameMatchState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraParameterDefinitionNameMatchState {
    #[default]
    NotStarted,
    Partial,
    Complete,
}

/// Environment flags controlling load-time parameter definition name matching.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FParamDefLoadEnvironment {
    pub is_editor: bool,
    pub is_running_commandlet: bool,
    pub is_running_cook_commandlet: bool,
    pub asset_registry_search_all_assets: bool,
    pub asset_registry_loading_assets: bool,
}

/// Deferred name-matching coordinator matching `NiagaraParameterDefinitionsSubscriberPrivate`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraParamDefNameMatchCoordinator {
    pub all_definitions_loaded: bool,
    pub has_name_matched: bool,
    pub is_flushing_deferred_syncs: bool,
    pub asset_registry_hook_registered: bool,
    pub deferred_owner_ids: Vec<u64>,
    pub flushed_owner_ids: Vec<u64>,
}

impl FNiagaraParamDefNameMatchCoordinator {
    /// Return true when the editor module is expected to load all definition assets (`IsFullLoadPending`).
    pub fn is_full_load_pending(&self, env: &FParamDefLoadEnvironment) -> bool {
        !self.all_definitions_loaded
            && env.is_editor
            && (!env.is_running_commandlet
                || env.is_running_cook_commandlet
                || env.asset_registry_search_all_assets)
    }

    /// Return true when name matching is permitted matching `CanNameMatch`.
    pub fn can_name_match(&self, env: &FParamDefLoadEnvironment) -> bool {
        self.all_definitions_loaded
            || (!self.is_full_load_pending(env) && !env.asset_registry_loading_assets)
    }

    /// Query global name match progress matching `GetNameMatchState`.
    pub fn get_name_match_state(
        &self,
        env: &FParamDefLoadEnvironment,
    ) -> ENiagaraParameterDefinitionNameMatchState {
        if self.can_name_match(env)
            && self.deferred_owner_ids.is_empty()
            && !self.is_flushing_deferred_syncs
        {
            return ENiagaraParameterDefinitionNameMatchState::Complete;
        }
        if self.has_name_matched {
            ENiagaraParameterDefinitionNameMatchState::Partial
        } else {
            ENiagaraParameterDefinitionNameMatchState::NotStarted
        }
    }

    /// Queue a deferred owner sync deduplicated by `owner_id` matching `AddDeferredSync`.
    pub fn add_deferred_sync(&mut self, owner_id: u64, env: &FParamDefLoadEnvironment) {
        if !self.is_full_load_pending(env) && !self.asset_registry_hook_registered {
            self.asset_registry_hook_registered = true;
        }
        if !self.deferred_owner_ids.contains(&owner_id) {
            self.deferred_owner_ids.push(owner_id);
        }
    }

    /// Flush all queued deferred syncs matching `FlushDeferredSyncs`.
    pub fn flush_deferred_syncs(&mut self) -> Vec<u64> {
        self.has_name_matched = true;
        self.is_flushing_deferred_syncs = true;
        let local = std::mem::take(&mut self.deferred_owner_ids);
        self.flushed_owner_ids.extend_from_slice(&local);
        self.is_flushing_deferred_syncs = false;
        local
    }

    /// Notify that all parameter definition assets finished loading (`OnAllParameterDefinitionsLoaded`).
    pub fn on_all_parameter_definitions_loaded(&mut self) -> Vec<u64> {
        self.all_definitions_loaded = true;
        self.flush_deferred_syncs()
    }

    /// Asset registry `OnFilesLoaded` callback matching `OnFilesLoaded`.
    pub fn on_files_loaded(&mut self, env: &FParamDefLoadEnvironment) -> Vec<u64> {
        self.asset_registry_hook_registered = false;
        if !self.is_full_load_pending(env) {
            self.flush_deferred_syncs()
        } else {
            Vec::new()
        }
    }
}

/// Parameter definition asset metadata tracked by subscriptions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraParameterDefinitionsAsset {
    pub unique_id: u128,
    pub package_name: String,
    pub change_id_hash: i32,
    pub parameter_ids: Vec<u128>,
}

/// Subscription entry matching `FParameterDefinitionsSubscription`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FParameterDefinitionsSubscription {
    pub definitions: Option<FNiagaraParameterDefinitionsAsset>,
    pub cached_change_id_hash: i32,
}

/// Synchronization arguments matching `FSynchronizeWithParameterDefinitionsArgs`.
#[derive(Clone, Debug, Default)]
pub struct FSynchronizeWithParameterDefinitionsArgs {
    pub force_gather_definitions: bool,
    pub subscribe_all_name_match_parameters: bool,
    pub specific_definitions_unique_ids: Vec<u128>,
    pub specific_dest_script_var_ids: Vec<u128>,
    pub additional_definition_ids: Vec<u128>,
}

/// Parameter definitions subscriber matching `INiagaraParameterDefinitionsSubscriber`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraParameterDefinitionsSubscriber {
    pub subscriptions: Vec<FParameterDefinitionsSubscription>,
    pub last_synced_target_ids: Vec<u128>,
    pub changed_broadcast_count: u32,
}

impl FNiagaraParameterDefinitionsSubscriber {
    /// Prune null subscriptions and run or defer name matching (`PostLoadDefinitionsSubscriptions`).
    pub fn post_load_definitions_subscriptions(
        &mut self,
        owner_id: u64,
        coordinator: &mut FNiagaraParamDefNameMatchCoordinator,
        env: &FParamDefLoadEnvironment,
    ) -> bool {
        let mut idx = self.subscriptions.len();
        while idx > 0 {
            idx -= 1;
            if self.subscriptions[idx].definitions.is_none() {
                self.subscriptions.swap_remove(idx);
            }
        }
        if coordinator.can_name_match(env) {
            coordinator.has_name_matched = true;
            let args = FSynchronizeWithParameterDefinitionsArgs {
                force_gather_definitions: true,
                subscribe_all_name_match_parameters: true,
                ..Default::default()
            };
            self.synchronize_with_parameter_definitions(&args);
            true
        } else {
            self.synchronize_with_parameter_definitions(
                &FSynchronizeWithParameterDefinitionsArgs::default(),
            );
            coordinator.add_deferred_sync(owner_id, env);
            false
        }
    }

    /// Subscribe to a parameter definition asset matching `SubscribeToParameterDefinitions`.
    pub fn subscribe(&mut self, def: FNiagaraParameterDefinitionsAsset) -> bool {
        if self.subscriptions.iter().any(|s| {
            s.definitions
                .as_ref()
                .is_some_and(|d| d.unique_id == def.unique_id)
        }) {
            return false;
        }
        let hash = def.change_id_hash;
        self.subscriptions.push(FParameterDefinitionsSubscription {
            definitions: Some(def),
            cached_change_id_hash: hash,
        });
        self.changed_broadcast_count += 1;
        true
    }

    /// Unsubscribe by unique ID and re-synchronize matching `UnsubscribeFromParameterDefinitions`.
    pub fn unsubscribe(&mut self, definitions_id: u128) -> bool {
        if let Some(idx) = self.subscriptions.iter().position(|s| {
            s.definitions
                .as_ref()
                .is_some_and(|d| d.unique_id == definitions_id)
        }) {
            self.subscriptions.swap_remove(idx);
            self.synchronize_with_parameter_definitions(
                &FSynchronizeWithParameterDefinitionsArgs::default(),
            );
            self.changed_broadcast_count += 1;
            return true;
        }
        false
    }

    /// Synchronize dirty or forced definitions matching `SynchronizeWithParameterDefinitions`.
    pub fn synchronize_with_parameter_definitions(
        &mut self,
        args: &FSynchronizeWithParameterDefinitionsArgs,
    ) -> Vec<u128> {
        let mut target_ids = Vec::new();
        for sub in &self.subscriptions {
            if let Some(def) = &sub.definitions
                && (args.force_gather_definitions
                    || sub.cached_change_id_hash != def.change_id_hash)
            {
                target_ids.push(def.unique_id);
            }
        }
        if !args.specific_definitions_unique_ids.is_empty() {
            target_ids.retain(|id| args.specific_definitions_unique_ids.contains(id));
        }
        for &extra_id in &args.additional_definition_ids {
            if !target_ids.contains(&extra_id) {
                target_ids.push(extra_id);
            }
        }
        self.last_synced_target_ids = target_ids.clone();

        if args.specific_dest_script_var_ids.is_empty() {
            self.mark_subscriptions_synchronized(&args.specific_definitions_unique_ids);
        }
        self.changed_broadcast_count += 1;
        target_ids
    }

    /// Refresh cached change ID hashes matching `MarkParameterDefinitionSubscriptionsSynchronized`.
    pub fn mark_subscriptions_synchronized(&mut self, synchronized_ids: &[u128]) {
        for sub in &mut self.subscriptions {
            if let Some(def) = &sub.definitions {
                if !synchronized_ids.is_empty() && !synchronized_ids.contains(&def.unique_id) {
                    continue;
                }
                sub.cached_change_id_hash = def.change_id_hash;
            }
        }
    }
}

/// Package classification used by `FCookDependencyWalker`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ECookDependencyPackageKind {
    Other,
    Definitions,
    Collection,
    ScriptOrEmitter,
    Redirector,
}

/// Asset-registry package graph passed to `FCookDependencyWalker`.
pub type FCookPackageRegistry = HashMap<String, FCookPackageNode>;

/// Asset-registry graph node for `FCookDependencyWalker`.
#[derive(Clone, Debug, Default)]
pub struct FCookPackageNode {
    pub kind: ECookDependencyPackageKind,
    pub dependencies: Vec<String>,
    pub loaded_subscription_packages: Vec<String>,
}

impl Default for ECookDependencyPackageKind {
    /// Default to `Other` (neither walked nor declared).
    fn default() -> Self {
        Self::Other
    }
}

/// Cycle-safe cook dependency walker matching `NiagaraParameterDefinitionsSubscriberPrivate::FCookDependencyWalker`.
pub struct FCookDependencyWalker<'a> {
    registry: &'a HashMap<String, FCookPackageNode>,
    visited: HashMap<String, bool>,
    to_walk: Vec<String>,
    declared: Vec<String>,
}

impl<'a> FCookDependencyWalker<'a> {
    /// Walk reachable Niagara definitions, collections, scripts, emitters, and redirectors from `root_package`.
    pub fn collect_cook_dependencies(
        root_package: &str,
        direct_subscription_packages: &[String],
        registry: &'a HashMap<String, FCookPackageNode>,
        is_package_asset: bool,
    ) -> Vec<String> {
        let mut declared: Vec<String> = direct_subscription_packages.to_vec();
        if is_package_asset {
            let mut walker = Self {
                registry,
                visited: HashMap::new(),
                to_walk: Vec::new(),
                declared: Vec::new(),
            };
            walker.walk(root_package);
            declared.extend(walker.declared);
        }
        declared.sort();
        declared.dedup();
        declared.retain(|pkg| pkg != root_package);
        declared
    }

    /// Execute worklist walk starting at `root_package`.
    fn walk(&mut self, root_package: &str) {
        self.visited.insert(root_package.to_string(), false);
        self.to_walk.push(root_package.to_string());
        self.add_loaded_subscriptions(root_package);

        while let Some(pkg) = self.to_walk.pop() {
            let deps = self
                .registry
                .get(&pkg)
                .map(|n| n.dependencies.clone())
                .unwrap_or_default();
            for dep in deps {
                self.visit_reference(&dep);
            }
        }
    }

    /// Visit one referenced package, resolving redirector chains without infinite loops.
    fn visit_reference(&mut self, pkg: &str) -> bool {
        if let Some(&was_declared) = self.visited.get(pkg) {
            return was_declared;
        }
        self.visited.insert(pkg.to_string(), false);

        let kind = self
            .registry
            .get(pkg)
            .map_or(ECookDependencyPackageKind::Other, |n| n.kind);
        let mut is_declared = false;
        match kind {
            ECookDependencyPackageKind::Definitions | ECookDependencyPackageKind::Collection => {
                is_declared = true;
            }
            ECookDependencyPackageKind::ScriptOrEmitter => {
                is_declared = true;
                self.to_walk.push(pkg.to_string());
                self.add_loaded_subscriptions(pkg);
            }
            ECookDependencyPackageKind::Redirector => {
                let targets = self
                    .registry
                    .get(pkg)
                    .map(|n| n.dependencies.clone())
                    .unwrap_or_default();
                for target in targets {
                    is_declared |= self.visit_reference(&target);
                }
            }
            ECookDependencyPackageKind::Other => {}
        }

        if is_declared {
            self.declared.push(pkg.to_string());
            self.visited.insert(pkg.to_string(), true);
        }
        is_declared
    }

    /// Add loaded subscription packages from scripts/emitters in `pkg`.
    fn add_loaded_subscriptions(&mut self, pkg: &str) {
        if let Some(node) = self.registry.get(pkg) {
            let mut seen: HashSet<&str> = HashSet::new();
            for sub_pkg in &node.loaded_subscription_packages {
                if seen.insert(sub_pkg.as_str()) {
                    self.declared.push(sub_pkg.clone());
                }
            }
        }
    }
}
