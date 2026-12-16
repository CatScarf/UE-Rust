use std::sync::{Arc, Mutex};

use hashbrown::HashMap;

use crate::niagara_component_pool::{ENiagaraPoolWorldType, UNiagaraComponentPool};
use crate::niagara_data_channel::ETickingGroup;
use crate::niagara_data_channel_manager::{FNiagaraDataChannelManager, FNiagaraReceiverId};
use crate::niagara_effect_type::{FNiagaraScalabilityManagedEntry, UNiagaraEffectType};
use crate::niagara_parameter_collection::{
    UNiagaraParameterCollection, UNiagaraParameterCollectionInstance,
};
use crate::niagara_scalability_manager::{
    FNiagaraScalabilityHandle, FNiagaraScalabilityManager, FNiagaraScalabilityTransition,
};

/// World manager tick pass matching UE `ENiagaraWorldManagerTickPass`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ENiagaraWorldManagerTickPass {
    NoneOverlapping,
    Overlapping,
}

/// Global scalability culling mode matching UE `ENiagaraScalabilityCullingMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraScalabilityCullingMode {
    #[default]
    Enabled,
    Paused,
    Disabled,
}

/// Cached camera viewpoint and frustum bounding sphere used for LOD distance and pre-culling.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraCachedViewInfo {
    pub view_origin: [f64; 3],
    pub view_forward: [f64; 3],
    pub max_view_distance: f64,
}

/// World-level coordinator owning Niagara pooling, data channels, parameter collections, and scalability.
pub struct FNiagaraWorldManager {
    pub world_type: ENiagaraPoolWorldType,
    pub world_time_seconds: f64,
    pub global_budget_use: f32,
    pub scalability_culling_mode: ENiagaraScalabilityCullingMode,
    pub component_pool: UNiagaraComponentPool,
    pub data_channel_manager: FNiagaraDataChannelManager,
    parameter_collections: HashMap<String, UNiagaraParameterCollectionInstance>,
    scalability_managers: HashMap<u64, FNiagaraScalabilityManager>,
    cached_views: Vec<FNiagaraCachedViewInfo>,
    tick_start_count: u64,
    tick_end_count: u64,
    b_is_tearing_down: bool,
}

impl Default for FNiagaraWorldManager {
    /// Construct a world manager for a game world.
    fn default() -> Self {
        Self::new(ENiagaraPoolWorldType::Game)
    }
}

impl FNiagaraWorldManager {
    /// Create a new world manager for `world_type`.
    pub fn new(world_type: ENiagaraPoolWorldType) -> Self {
        Self {
            world_type,
            world_time_seconds: 0.0,
            global_budget_use: 0.0,
            scalability_culling_mode: ENiagaraScalabilityCullingMode::Enabled,
            component_pool: UNiagaraComponentPool::new(world_type),
            data_channel_manager: FNiagaraDataChannelManager::new(),
            parameter_collections: HashMap::new(),
            scalability_managers: HashMap::new(),
            cached_views: Vec::new(),
            tick_start_count: 0,
            tick_end_count: 0,
            b_is_tearing_down: false,
        }
    }

    /// Replace the cached player camera viewpoints for the current frame.
    pub fn set_cached_views(&mut self, views: Vec<FNiagaraCachedViewInfo>) {
        self.cached_views = views;
    }

    /// Return the currently cached camera views.
    pub fn get_cached_view_info(&self) -> &[FNiagaraCachedViewInfo] {
        &self.cached_views
    }

    /// Compute distance to the nearest cached viewpoint matching UE `GetLODDistance`.
    pub fn get_lod_distance(&self, location: [f64; 3]) -> f64 {
        if self.cached_views.is_empty() {
            return 0.0;
        }
        let mut min_dist_sq = f64::MAX;
        for view in &self.cached_views {
            let dx = location[0] - view.view_origin[0];
            let dy = location[1] - view.view_origin[1];
            let dz = location[2] - view.view_origin[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 < min_dist_sq {
                min_dist_sq = d2;
            }
        }
        min_dist_sq.sqrt()
    }

    /// Get or instantiate a world-scoped `UNiagaraParameterCollectionInstance`.
    pub fn get_parameter_collection(
        &mut self,
        collection: Arc<Mutex<UNiagaraParameterCollection>>,
    ) -> &mut UNiagaraParameterCollectionInstance {
        let key = collection
            .lock()
            .map(|c| c.get_namespace().to_string())
            .unwrap_or_default();
        self.parameter_collections
            .entry(key)
            .or_insert_with(|| UNiagaraParameterCollectionInstance::new(Some(collection)))
    }

    /// Tick all registered parameter collection instances, flushing dirty MPC parameters.
    pub fn tick_parameter_collections(&mut self) -> usize {
        let count = self.parameter_collections.len();
        for inst in self.parameter_collections.values_mut() {
            inst.tick();
        }
        count
    }

    /// Clear all cached parameter collection instances.
    pub fn cleanup_parameter_collections(&mut self) {
        self.parameter_collections.clear();
    }

    /// Register a system instance with the scalability manager for `effect_type_id`.
    pub fn register_with_scalability_manager(
        &mut self,
        effect_type_id: u64,
        effect_type: &UNiagaraEffectType,
        system_id: u64,
        entry: FNiagaraScalabilityManagedEntry,
    ) -> FNiagaraScalabilityHandle {
        let mgr = self
            .scalability_managers
            .entry(effect_type_id)
            .or_insert_with(|| FNiagaraScalabilityManager::new(effect_type.clone()));
        mgr.register(system_id, entry)
    }

    /// Unregister an instance from its effect-type scalability manager.
    pub fn unregister_with_scalability_manager(
        &mut self,
        effect_type_id: u64,
        handle: FNiagaraScalabilityHandle,
    ) -> bool {
        self.scalability_managers
            .get_mut(&effect_type_id)
            .is_some_and(|mgr| mgr.unregister(handle))
    }

    /// Return whether an effect at `location` should be pre-culled before spawning.
    pub fn should_pre_cull(
        &self,
        effect_type_id: u64,
        effect_type: &UNiagaraEffectType,
        system_id: u64,
        location: [f64; 3],
    ) -> bool {
        if self.scalability_culling_mode != ENiagaraScalabilityCullingMode::Enabled {
            return false;
        }
        let settings = effect_type.get_active_system_scalability_settings();
        if !settings.b_active_on_platform {
            return true;
        }
        if settings.budget_scaling.b_cull_by_global_budget
            && self.global_budget_use > settings.budget_scaling.max_global_budget_usage
        {
            return true;
        }
        if settings.b_cull_by_distance {
            let dist_scale = if settings
                .budget_scaling
                .b_scale_max_distance_by_global_budget_use
            {
                settings
                    .budget_scaling
                    .max_distance_scale_by_global_budget_use
                    .evaluate(self.global_budget_use)
            } else {
                1.0
            };
            let lod_dist = self.get_lod_distance(location) as f32;
            if lod_dist > settings.max_distance * dist_scale {
                return true;
            }
        }
        if let Some(mgr) = self.scalability_managers.get(&effect_type_id) {
            if settings.b_cull_max_instance_count
                && (mgr.num_registered_entries() as i32) >= settings.max_instances
            {
                return true;
            }
            if settings.b_cull_per_system_max_instance_count
                && (mgr.total_entries_for_system(system_id) as i32) >= settings.max_system_instances
            {
                return true;
            }
        }
        false
    }

    /// Update all scalability managers for the current frame.
    pub fn update_scalability_managers(
        &mut self,
        delta_seconds: f32,
        b_new_spawns_only: bool,
    ) -> Vec<(u64, FNiagaraScalabilityTransition)> {
        if self.scalability_culling_mode != ENiagaraScalabilityCullingMode::Enabled {
            return Vec::new();
        }
        let mut all_transitions = Vec::new();
        let time = self.world_time_seconds;
        let budget = self.global_budget_use;
        for (&effect_id, mgr) in &mut self.scalability_managers {
            for t in mgr.update(delta_seconds, time, budget, b_new_spawns_only) {
                all_transitions.push((effect_id, t));
            }
        }
        all_transitions
    }

    /// Notify all scalability managers to refresh owner-based culling allowances.
    pub fn refresh_owner_allows_scalability(&mut self) {
        for mgr in self.scalability_managers.values_mut() {
            mgr.on_refresh_owner_allows_scalability();
        }
    }

    /// Begin world ticking: advance world clock, parameter collections, and data channels.
    pub fn tick_start(&mut self, delta_seconds: f32) {
        self.world_time_seconds += f64::from(delta_seconds.max(0.0));
        self.tick_start_count += 1;
        self.tick_parameter_collections();
        self.data_channel_manager.begin_frame(delta_seconds);
    }

    /// Execute one tick group across data channels and deferred receiver restarts.
    pub fn tick<F>(
        &mut self,
        _tick_pass: ENiagaraWorldManagerTickPass,
        tick_group: ETickingGroup,
        delta_seconds: f32,
        on_restart: F,
    ) where
        F: FnMut(FNiagaraReceiverId) -> bool,
    {
        self.data_channel_manager
            .tick(delta_seconds, tick_group, on_restart);
    }

    /// Post-actor world tick: update scalability managers and periodic pool eviction.
    pub fn post_actor_tick(
        &mut self,
        delta_seconds: f32,
    ) -> Vec<(u64, FNiagaraScalabilityTransition)> {
        self.component_pool
            .periodic_cleanup(self.world_time_seconds);
        self.update_scalability_managers(delta_seconds, false)
    }

    /// End world ticking: flush end-of-frame data channel updates.
    pub fn tick_end(&mut self, delta_seconds: f32) {
        self.data_channel_manager.end_frame(delta_seconds);
        self.tick_end_count += 1;
    }

    /// Mark world as tearing down so pooled components destroy on reclaim.
    pub fn on_world_begin_tear_down(&mut self) {
        self.b_is_tearing_down = true;
        self.component_pool.b_world_tearing_down = true;
    }

    /// Clean up pools, data channels, parameter collections, and scalability managers on world teardown.
    pub fn on_world_cleanup(&mut self, b_cleanup_resources: bool) {
        self.on_world_begin_tear_down();
        if b_cleanup_resources {
            self.component_pool.cleanup(true);
            self.data_channel_manager.cleanup();
            self.cleanup_parameter_collections();
            self.scalability_managers.clear();
        }
    }

    /// Return total start/end frame tick counts processed by this world manager.
    pub fn tick_counts(&self) -> (u64, u64) {
        (self.tick_start_count, self.tick_end_count)
    }
}
