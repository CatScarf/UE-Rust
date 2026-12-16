use std::sync::{Arc, Mutex};

use slotmap::DefaultKey;

use crate::UNiagaraSystem;
use crate::niagara_component_pool::{
    ENCPoolMethod, FNiagaraSystemPoolConfig, FNiagaraSystemTemplateId,
};
use crate::niagara_parameter_collection::{
    UNiagaraParameterCollection, UNiagaraParameterCollectionInstance,
};
use crate::niagara_world_manager::FNiagaraWorldManager;

/// Spawn parameters matching UE 6 `FFXSystemSpawnParameters`.
#[derive(Clone, Debug)]
pub struct FFXSystemSpawnParameters {
    pub template_id: FNiagaraSystemTemplateId,
    pub effect_type_id: u64,
    pub location: [f64; 3],
    pub scale: [f32; 3],
    pub attach_parent: Option<u64>,
    pub b_auto_destroy: bool,
    pub b_auto_activate: bool,
    pub pooling_method: ENCPoolMethod,
    pub b_pre_cull_check: bool,
}

impl Default for FFXSystemSpawnParameters {
    /// Construct default spawn parameters matching `UNiagaraFunctionLibrary::SpawnSystemAtLocation`.
    fn default() -> Self {
        Self {
            template_id: FNiagaraSystemTemplateId(0),
            effect_type_id: 0,
            location: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
            attach_parent: None,
            b_auto_destroy: true,
            b_auto_activate: true,
            pooling_method: ENCPoolMethod::None,
            b_pre_cull_check: true,
        }
    }
}

/// Summary descriptor for an emitter returned by `UNiagaraFunctionLibrary::get_all_emitters`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraMinimalEmitterInfo {
    pub emitter_name: String,
    pub b_is_enabled: bool,
    pub b_is_lightweight: bool,
}

/// Summary descriptor for a user parameter returned by `UNiagaraFunctionLibrary::get_all_user_parameters`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraUserParameterInfo {
    pub parameter_name: String,
    pub type_name: String,
    pub parameter_size_bytes: i32,
    pub b_is_enum_type: bool,
}

/// Allocator for hardware ray-traced collision group IDs matching `UNiagaraFunctionLibrary`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraRayTracedCollisionGroupAllocator {
    next_group: i32,
    free_groups: Vec<i32>,
    max_groups: i32,
}

impl FNiagaraRayTracedCollisionGroupAllocator {
    /// Construct a collision group allocator capped at `max_groups`.
    pub fn new(max_groups: i32) -> Self {
        Self {
            next_group: 0,
            free_groups: Vec::new(),
            max_groups: max_groups.max(0),
        }
    }

    /// Acquire a free HWRT collision group ID, or return `-1` when exhausted.
    pub fn acquire(&mut self) -> i32 {
        if let Some(id) = self.free_groups.pop() {
            return id;
        }
        if self.next_group >= self.max_groups {
            return -1;
        }
        let id = self.next_group;
        self.next_group += 1;
        id
    }

    /// Release a previously acquired collision group ID back for reuse.
    pub fn release(&mut self, group_id: i32) -> bool {
        if group_id < 0 || group_id >= self.next_group || self.free_groups.contains(&group_id) {
            return false;
        }
        self.free_groups.push(group_id);
        true
    }
}

/// Blueprint & C++ utility facade matching UE 6 `UNiagaraFunctionLibrary`.
pub struct UNiagaraFunctionLibrary;

impl UNiagaraFunctionLibrary {
    /// Spawn a Niagara component at a world location, running scalability pre-cull and pooling.
    pub fn spawn_system_at_location(
        world: &mut FNiagaraWorldManager,
        system: &UNiagaraSystem,
        params: &FFXSystemSpawnParameters,
    ) -> Option<DefaultKey> {
        if params.b_pre_cull_check
            && let Some(effect_type) = &system.effect_type
            && world.should_pre_cull(
                params.effect_type_id,
                effect_type,
                params.template_id.0,
                params.location,
            )
        {
            return None;
        }

        let pool_cfg = FNiagaraSystemPoolConfig {
            template_id: params.template_id,
            max_pool_size: system.max_pool_size,
            pool_prime_size: system.pool_prime_size,
            b_fully_loaded: true,
        };
        let key = world.component_pool.create_world_particle_system(
            pool_cfg,
            params.pooling_method,
            world.world_time_seconds,
        );
        if let Some(comp) = world.component_pool.get_component_mut(key) {
            comp.relative_scale_3d = params.scale;
            comp.attach_parent = params.attach_parent;
            comp.b_auto_destroy = params.b_auto_destroy;
            comp.b_auto_activate = params.b_auto_activate;
            comp.b_registered = true;
            comp.b_active = params.b_auto_activate;
            comp.b_visible = true;
            comp.b_system_instance_initialized = true;
        }
        Some(key)
    }

    /// Spawn a Niagara component attached to a parent component ID.
    pub fn spawn_system_attached(
        world: &mut FNiagaraWorldManager,
        system: &UNiagaraSystem,
        attach_parent: u64,
        params: &FFXSystemSpawnParameters,
    ) -> Option<DefaultKey> {
        let mut attached_params = params.clone();
        attached_params.attach_parent = Some(attach_parent);
        Self::spawn_system_at_location(world, system, &attached_params)
    }

    /// Return minimal metadata for every stateful and stateless emitter in `system`.
    pub fn get_all_emitters(system: &UNiagaraSystem) -> Vec<FNiagaraMinimalEmitterInfo> {
        let mut out = Vec::with_capacity(system.emitters.len() + system.stateless.len());
        for (idx, _emitter) in system.emitters.iter().enumerate() {
            out.push(FNiagaraMinimalEmitterInfo {
                emitter_name: format!("Emitter_{idx}"),
                b_is_enabled: true,
                b_is_lightweight: false,
            });
        }
        for (idx, _stateless) in system.stateless.iter().enumerate() {
            out.push(FNiagaraMinimalEmitterInfo {
                emitter_name: format!("StatelessEmitter_{idx}"),
                b_is_enabled: true,
                b_is_lightweight: true,
            });
        }
        out
    }

    /// Retrieve or instantiate a world parameter collection instance via `world`.
    pub fn get_niagara_parameter_collection(
        world: &mut FNiagaraWorldManager,
        collection: Arc<Mutex<UNiagaraParameterCollection>>,
    ) -> &mut UNiagaraParameterCollectionInstance {
        world.get_parameter_collection(collection)
    }
}
