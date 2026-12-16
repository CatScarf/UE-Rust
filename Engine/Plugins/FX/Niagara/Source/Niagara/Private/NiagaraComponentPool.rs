use hashbrown::HashMap;
use slotmap::{DefaultKey, SlotMap};

/// Pooling lifecycle mode matching UE `ENCPoolMethod`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENCPoolMethod {
    #[default]
    None,
    AutoRelease,
    ManualRelease,
    ManualReleaseOnComplete,
    FreeInPool,
}

/// World type relevant to pool priming rules.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraPoolWorldType {
    #[default]
    Game,
    PIE,
    Editor,
    EditorPreview,
}

impl ENiagaraPoolWorldType {
    /// Return whether priming is permitted for this world type.
    pub fn is_game_world(self) -> bool {
        matches!(self, Self::Game | Self::PIE)
    }
}

/// System template identifier used as the pool map key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FNiagaraSystemTemplateId(pub u64);

/// Template pooling parameters extracted from `UNiagaraSystem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraSystemPoolConfig {
    pub template_id: FNiagaraSystemTemplateId,
    pub max_pool_size: u32,
    pub pool_prime_size: u32,
    pub b_fully_loaded: bool,
}

impl Default for FNiagaraSystemPoolConfig {
    /// Create a default system pool configuration matching UE `UNiagaraSystem`.
    fn default() -> Self {
        Self {
            template_id: FNiagaraSystemTemplateId(0),
            max_pool_size: 32,
            pool_prime_size: 0,
            b_fully_loaded: true,
        }
    }
}

/// Runtime Niagara component state tracked by `UNiagaraComponentPool`.
#[derive(Clone, Debug, PartialEq)]
pub struct FPooledNiagaraComponent {
    pub asset: FNiagaraSystemTemplateId,
    pub pooling_method: ENCPoolMethod,
    pub attach_parent: Option<u64>,
    pub relative_scale_3d: [f32; 3],
    pub b_absolute_location: bool,
    pub b_absolute_rotation: bool,
    pub b_absolute_scale: bool,
    pub b_cast_shadow: bool,
    pub b_visible: bool,
    pub b_visible_in_ray_tracing: bool,
    pub b_auto_destroy: bool,
    pub b_auto_activate: bool,
    pub b_registered: bool,
    pub b_active: bool,
    pub b_system_instance_initialized: bool,
    pub ld_max_draw_distance: f32,
    pub b_destroyed: bool,
}

impl FPooledNiagaraComponent {
    /// Create a fresh unpooled component bound to `template_id`.
    pub fn new(template_id: FNiagaraSystemTemplateId) -> Self {
        Self {
            asset: template_id,
            pooling_method: ENCPoolMethod::None,
            attach_parent: None,
            relative_scale_3d: [1.0, 1.0, 1.0],
            b_absolute_location: false,
            b_absolute_rotation: false,
            b_absolute_scale: false,
            b_cast_shadow: false,
            b_visible: true,
            b_visible_in_ray_tracing: false,
            b_auto_destroy: false,
            b_auto_activate: false,
            b_registered: false,
            b_active: false,
            b_system_instance_initialized: false,
            ld_max_draw_distance: f32::MAX,
            b_destroyed: false,
        }
    }

    /// Return whether the component has been destroyed rather than retained.
    pub fn is_destroyed(&self) -> bool {
        self.b_destroyed
    }

    /// Mark this component as destroyed and unregistered.
    pub fn destroy_component(&mut self) {
        self.b_active = false;
        self.b_registered = false;
        self.b_visible = false;
        self.attach_parent = None;
        self.b_destroyed = true;
    }

    /// Re-enable visibility when a component is popped from the free pool.
    pub fn on_pooled_reuse(&mut self) {
        self.b_visible = true;
        self.b_active = false;
    }
}

/// Free element entry inside one per-template `FNCPool`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNCPoolElement {
    pub component: DefaultKey,
    pub last_used_time: f64,
}

/// Per-system free component pool matching UE `FNCPool`.
#[derive(Clone, Debug, Default)]
pub struct FNCPool {
    pub free_elements: Vec<FNCPoolElement>,
}

impl FNCPool {
    /// Destroy every free component in this pool and clear storage.
    pub fn cleanup(&mut self, components: &mut SlotMap<DefaultKey, FPooledNiagaraComponent>) {
        let mut idx = 0usize;
        while idx < self.free_elements.len() {
            let key = self.free_elements[idx].component;
            if let Some(comp) = components.get_mut(key) {
                comp.pooling_method = ENCPoolMethod::None;
                comp.destroy_component();
            }
            idx += 1;
        }
        self.free_elements.clear();
    }

    /// Pop a valid free component or allocate a new one for `template`.
    pub fn acquire(
        &mut self,
        components: &mut SlotMap<DefaultKey, FPooledNiagaraComponent>,
        template: FNiagaraSystemTemplateId,
        pooling_method: ENCPoolMethod,
        b_force_new: bool,
    ) -> DefaultKey {
        let mut reused: Option<DefaultKey> = None;
        if !b_force_new {
            while let Some(elem) = self.free_elements.pop() {
                if let Some(comp) = components.get_mut(elem.component)
                    && !comp.b_destroyed
                    && comp.asset == template
                {
                    comp.on_pooled_reuse();
                    reused = Some(elem.component);
                    break;
                }
            }
        }
        let key = match reused {
            Some(k) => k,
            None => {
                let mut comp = FPooledNiagaraComponent::new(template);
                comp.b_auto_destroy = false;
                comp.b_auto_activate = false;
                comp.b_visible_in_ray_tracing = false;
                components.insert(comp)
            }
        };
        if let Some(comp) = components.get_mut(key) {
            comp.pooling_method = pooling_method;
        }
        key
    }

    /// Return a component to the free pool or destroy it if disabled, full, or tearing down.
    pub fn reclaim(
        &mut self,
        components: &mut SlotMap<DefaultKey, FPooledNiagaraComponent>,
        key: DefaultKey,
        max_pool_size: u32,
        current_time_seconds: f64,
        options: FPoolReclaimOptions,
    ) {
        let Some(comp) = components.get_mut(key) else {
            return;
        };
        if comp.b_destroyed {
            return;
        }
        if options.b_pooling_enabled
            && (self.free_elements.len() as u32) < max_pool_size
            && !options.b_world_tearing_down
        {
            comp.b_active = false;
            comp.attach_parent = None;
            comp.relative_scale_3d = [1.0, 1.0, 1.0];
            comp.b_absolute_location = false;
            comp.b_absolute_rotation = false;
            comp.b_absolute_scale = false;
            comp.b_cast_shadow = false;
            if options.b_keep_registered {
                comp.b_visible = false;
            } else {
                comp.b_registered = false;
            }
            comp.ld_max_draw_distance = f32::MAX;
            comp.pooling_method = ENCPoolMethod::FreeInPool;
            self.free_elements.push(FNCPoolElement {
                component: key,
                last_used_time: current_time_seconds,
            });
        } else {
            comp.pooling_method = ENCPoolMethod::None;
            comp.destroy_component();
        }
    }

    /// Remove a specific component from the free list using swap-remove.
    pub fn remove_component(&mut self, key: DefaultKey) -> bool {
        if let Some(pos) = self.free_elements.iter().position(|e| e.component == key) {
            self.free_elements.swap_remove(pos);
            true
        } else {
            false
        }
    }

    /// Destroy unused free components older than `kill_time` while preserving `prime_size`.
    pub fn kill_unused_components(
        &mut self,
        components: &mut SlotMap<DefaultKey, FPooledNiagaraComponent>,
        kill_time: f64,
        prime_size: u32,
        b_allow_primed_pools: bool,
    ) {
        let min_keep = if b_allow_primed_pools {
            prime_size as usize
        } else {
            0
        };
        let mut i = 0usize;
        while i < self.free_elements.len() && self.free_elements.len() > min_keep {
            if self.free_elements[i].last_used_time < kill_time {
                let key = self.free_elements[i].component;
                if let Some(comp) = components.get_mut(key) {
                    comp.pooling_method = ENCPoolMethod::None;
                    comp.destroy_component();
                }
                self.free_elements.swap_remove(i);
            } else {
                i += 1;
            }
        }
        self.free_elements.shrink_to_fit();
    }

    /// Return the number of free components held in this pool.
    pub fn num_components(&self) -> usize {
        self.free_elements.len()
    }
}

/// Runtime options passed to `FNCPool::reclaim`.
#[derive(Clone, Copy, Debug)]
pub struct FPoolReclaimOptions {
    pub b_pooling_enabled: bool,
    pub b_world_tearing_down: bool,
    pub b_keep_registered: bool,
}

/// World-level Niagara component pool matching UE `UNiagaraComponentPool`.
#[derive(Debug)]
pub struct UNiagaraComponentPool {
    pub b_enabled: bool,
    pub b_allow_primed_pools: bool,
    pub b_keep_components_registered: bool,
    pub kill_unused_time_seconds: f64,
    pub clean_interval_seconds: f64,
    pub world_type: ENiagaraPoolWorldType,
    pub b_world_tearing_down: bool,
    pub last_pool_clean_time: f64,
    pub max_used: usize,
    components: SlotMap<DefaultKey, FPooledNiagaraComponent>,
    template_configs: HashMap<FNiagaraSystemTemplateId, FNiagaraSystemPoolConfig>,
    world_particle_system_pools: HashMap<FNiagaraSystemTemplateId, FNCPool>,
    in_use_auto: Vec<DefaultKey>,
    in_use_manual: Vec<DefaultKey>,
}

impl Default for UNiagaraComponentPool {
    /// Construct a component pool matching UE 6 CVar defaults.
    fn default() -> Self {
        Self {
            b_enabled: true,
            b_allow_primed_pools: true,
            b_keep_components_registered: true,
            kill_unused_time_seconds: 180.0,
            clean_interval_seconds: 30.0,
            world_type: ENiagaraPoolWorldType::Game,
            b_world_tearing_down: false,
            last_pool_clean_time: 0.0,
            max_used: 0,
            components: SlotMap::new(),
            template_configs: HashMap::new(),
            world_particle_system_pools: HashMap::new(),
            in_use_auto: Vec::new(),
            in_use_manual: Vec::new(),
        }
    }
}

impl UNiagaraComponentPool {
    /// Create a new component pool for the given world type.
    pub fn new(world_type: ENiagaraPoolWorldType) -> Self {
        Self {
            world_type,
            ..Default::default()
        }
    }

    /// Return whether pooling is enabled.
    pub fn enabled(&self) -> bool {
        self.b_enabled
    }

    /// Register or update a system template's pool configuration.
    pub fn register_template(&mut self, config: FNiagaraSystemPoolConfig) {
        self.template_configs.insert(config.template_id, config);
    }

    /// Pre-create up to `min(pool_prime_size, max_pool_size)` free components in game worlds.
    pub fn prime_pool(&mut self, config: FNiagaraSystemPoolConfig, current_time: f64) {
        if !self.b_enabled
            || !self.b_allow_primed_pools
            || !self.world_type.is_game_world()
            || !config.b_fully_loaded
        {
            return;
        }
        self.template_configs.insert(config.template_id, config);
        let prime_count = config.pool_prime_size.min(config.max_pool_size) as usize;
        if prime_count == 0 {
            return;
        }
        let pool = self
            .world_particle_system_pools
            .entry(config.template_id)
            .or_default();
        while pool.free_elements.len() < prime_count {
            let key = pool.acquire(
                &mut self.components,
                config.template_id,
                ENCPoolMethod::ManualRelease,
                true,
            );
            if let Some(comp) = self.components.get_mut(key) {
                comp.b_system_instance_initialized = true;
                comp.b_registered = true;
            }
            pool.reclaim(
                &mut self.components,
                key,
                config.max_pool_size,
                current_time,
                FPoolReclaimOptions {
                    b_pooling_enabled: true,
                    b_world_tearing_down: false,
                    b_keep_registered: self.b_keep_components_registered,
                },
            );
        }
    }

    /// Acquire a pooled component (or create an unpooled component if pooling is disabled).
    pub fn create_world_particle_system(
        &mut self,
        config: FNiagaraSystemPoolConfig,
        pooling_method: ENCPoolMethod,
        current_time: f64,
    ) -> DefaultKey {
        self.template_configs.insert(config.template_id, config);
        if self.b_enabled
            && pooling_method != ENCPoolMethod::None
            && config.max_pool_size > 0
            && !self.b_world_tearing_down
        {
            self.periodic_cleanup(current_time);
            let pool = self
                .world_particle_system_pools
                .entry(config.template_id)
                .or_default();
            let key = pool.acquire(
                &mut self.components,
                config.template_id,
                pooling_method,
                false,
            );
            match pooling_method {
                ENCPoolMethod::AutoRelease => self.in_use_auto.push(key),
                ENCPoolMethod::ManualRelease | ENCPoolMethod::ManualReleaseOnComplete => {
                    self.in_use_manual.push(key);
                }
                _ => {}
            }
            self.max_used = self
                .max_used
                .max(self.in_use_auto.len() + self.in_use_manual.len());
            key
        } else {
            let mut comp = FPooledNiagaraComponent::new(config.template_id);
            comp.pooling_method = ENCPoolMethod::None;
            self.components.insert(comp)
        }
    }

    /// Release an in-use component back to its template pool or destroy it.
    pub fn reclaim_world_particle_system(&mut self, key: DefaultKey, current_time: f64) {
        self.in_use_auto.retain(|&k| k != key);
        self.in_use_manual.retain(|&k| k != key);
        let Some(comp) = self.components.get(key) else {
            return;
        };
        if comp.b_destroyed || comp.pooling_method == ENCPoolMethod::FreeInPool {
            return;
        }
        let template_id = comp.asset;
        let max_pool_size = self
            .template_configs
            .get(&template_id)
            .map_or(0, |c| c.max_pool_size);
        let pool = self
            .world_particle_system_pools
            .entry(template_id)
            .or_default();
        pool.reclaim(
            &mut self.components,
            key,
            max_pool_size,
            current_time,
            FPoolReclaimOptions {
                b_pooling_enabled: self.b_enabled,
                b_world_tearing_down: self.b_world_tearing_down,
                b_keep_registered: self.b_keep_components_registered,
            },
        );
    }

    /// Destroy all free components of a single template while keeping other templates intact.
    pub fn clear_pool(&mut self, template_id: FNiagaraSystemTemplateId) {
        if let Some(pool) = self.world_particle_system_pools.get_mut(&template_id) {
            pool.cleanup(&mut self.components);
        }
    }

    /// Remove and destroy all free pooled components belonging to `template_id`.
    pub fn remove_components_by_system(&mut self, template_id: FNiagaraSystemTemplateId) {
        if let Some(mut pool) = self.world_particle_system_pools.remove(&template_id) {
            pool.cleanup(&mut self.components);
        }
    }

    /// Handle external destruction of a pooled component.
    pub fn pooled_component_destroyed(&mut self, key: DefaultKey) {
        self.in_use_auto.retain(|&k| k != key);
        self.in_use_manual.retain(|&k| k != key);
        if let Some(comp) = self.components.get(key) {
            let template_id = comp.asset;
            if let Some(pool) = self.world_particle_system_pools.get_mut(&template_id) {
                pool.remove_component(key);
            }
        }
    }

    /// Destroy all free and in-use components owned by this world pool; safe to call repeatedly.
    pub fn cleanup(&mut self, b_cleanup_world_components: bool) {
        let keys: Vec<FNiagaraSystemTemplateId> =
            self.world_particle_system_pools.keys().copied().collect();
        for template_id in keys {
            if let Some(pool) = self.world_particle_system_pools.get_mut(&template_id) {
                pool.cleanup(&mut self.components);
            }
        }
        self.world_particle_system_pools.clear();
        self.in_use_auto.clear();
        self.in_use_manual.clear();
        if b_cleanup_world_components {
            for (_, comp) in &mut self.components {
                if !comp.b_destroyed {
                    comp.pooling_method = ENCPoolMethod::None;
                    comp.destroy_component();
                }
            }
        }
    }

    /// Evict expired free components across all pools when the clean interval elapses.
    pub fn periodic_cleanup(&mut self, current_time: f64) {
        if current_time - self.last_pool_clean_time < self.clean_interval_seconds {
            return;
        }
        self.last_pool_clean_time = current_time;
        let kill_time = current_time - self.kill_unused_time_seconds;
        let b_allow_primed = self.b_allow_primed_pools;
        for (template_id, pool) in &mut self.world_particle_system_pools {
            let prime_size = self
                .template_configs
                .get(template_id)
                .map_or(0, |c| c.pool_prime_size);
            pool.kill_unused_components(
                &mut self.components,
                kill_time,
                prime_size,
                b_allow_primed,
            );
        }
    }

    /// Count currently free components held in the pool for `template_id`.
    pub fn count_free_in_pool(&self, template_id: FNiagaraSystemTemplateId) -> usize {
        self.world_particle_system_pools
            .get(&template_id)
            .map_or(0, FNCPool::num_components)
    }

    /// Read a component's current state by handle.
    pub fn get_component(&self, key: DefaultKey) -> Option<&FPooledNiagaraComponent> {
        self.components.get(key)
    }

    /// Mutably access a component's current state by handle.
    pub fn get_component_mut(&mut self, key: DefaultKey) -> Option<&mut FPooledNiagaraComponent> {
        self.components.get_mut(key)
    }
}
