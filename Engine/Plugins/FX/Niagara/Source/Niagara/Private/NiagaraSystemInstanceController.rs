use std::sync::Arc;

use ue_core::transform::FTransform;

use crate::niagara_component::{
    ENiagaraExecutionState, ENiagaraTickBehavior, FNiagaraUserOverrideStore,
    FNiagaraUserParameterValue,
};
use crate::niagara_gpu_instance_count_manager::ENiagaraGpuComputeTickStage;
use crate::{FNiagaraSystemInstance, UNiagaraSystem};

/// Material and UV streaming scale pair (`FNiagaraMaterialAndScale`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraMaterialAndScale {
    pub material_id: u64,
    pub scale: f32,
}

/// Per-renderer material override slot tracked by `FNiagaraSystemInstanceController`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FNiagaraMaterialOverride {
    pub renderer_index: usize,
    pub material_sub_index: i32,
    pub material_id: u64,
}

/// Initialization options for `FNiagaraSystemInstanceController::initialize`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraControllerInitParams {
    pub tick_behavior: ENiagaraTickBehavior,
    pub b_pooled: bool,
    pub random_seed_offset: i32,
    pub b_force_solo: bool,
    pub warmup_tick_count: i32,
    pub warmup_tick_delta: f32,
    pub system_revision: u32,
}

impl Default for FNiagaraControllerInitParams {
    /// Construct default controller initialization parameters.
    fn default() -> Self {
        Self {
            tick_behavior: ENiagaraTickBehavior::UsePrereqs,
            b_pooled: false,
            random_seed_offset: 0,
            b_force_solo: false,
            warmup_tick_count: 0,
            warmup_tick_delta: 1.0 / 15.0,
            system_revision: 1,
        }
    }
}

/// Controller mediating lifecycle and async updates for a `FNiagaraSystemInstance`.
pub struct FNiagaraSystemInstanceController {
    instance_id: u64,
    system_instance: Option<FNiagaraSystemInstance>,
    override_parameters: FNiagaraUserOverrideStore,
    emitter_materials: Vec<FNiagaraMaterialOverride>,
    tick_behavior: ENiagaraTickBehavior,
    built_system_revision: u32,
    random_seed_offset: i32,
    b_is_solo: bool,
    b_is_paused: bool,
    pub b_needs_renderer_recache: bool,
    pub b_needs_override_parameters_ticked: bool,
    pub b_needs_update_emitter_materials: bool,
    execution_state: ENiagaraExecutionState,
    requested_execution_state: ENiagaraExecutionState,
    owner_velocity_override: [f32; 3],
    gpu_tick_stage: ENiagaraGpuComputeTickStage,
    simulated_age: f64,
}

impl Default for FNiagaraSystemInstanceController {
    /// Construct an uninitialized system instance controller.
    fn default() -> Self {
        Self {
            instance_id: 0,
            system_instance: None,
            override_parameters: FNiagaraUserOverrideStore::default(),
            emitter_materials: Vec::new(),
            tick_behavior: ENiagaraTickBehavior::UsePrereqs,
            built_system_revision: 0,
            random_seed_offset: 0,
            b_is_solo: false,
            b_is_paused: false,
            b_needs_renderer_recache: false,
            b_needs_override_parameters_ticked: false,
            b_needs_update_emitter_materials: false,
            execution_state: ENiagaraExecutionState::Inactive,
            requested_execution_state: ENiagaraExecutionState::Inactive,
            owner_velocity_override: [0.0; 3],
            gpu_tick_stage: ENiagaraGpuComputeTickStage::PreInitViews,
            simulated_age: 0.0,
        }
    }
}

impl FNiagaraSystemInstanceController {
    /// Initialize the controller with a new `FNiagaraSystemInstance` and optional warmup ticks.
    pub fn initialize(
        &mut self,
        instance_id: u64,
        system: Arc<UNiagaraSystem>,
        initial_transform: FTransform,
        params: FNiagaraControllerInitParams,
    ) {
        self.instance_id = instance_id;
        self.tick_behavior = params.tick_behavior;
        self.random_seed_offset = params.random_seed_offset;
        self.b_is_solo = params.b_force_solo;
        self.built_system_revision = params.system_revision;
        self.b_is_paused = false;
        self.b_needs_renderer_recache = true;
        self.b_needs_update_emitter_materials = true;
        self.simulated_age = 0.0;

        let mut instance =
            FNiagaraSystemInstance::new(system, initial_transform, true, !params.b_pooled);
        instance.init_data_interfaces(instance_id, None);
        if params.warmup_tick_count > 0 && params.warmup_tick_delta > 0.0 {
            for _ in 0..params.warmup_tick_count {
                instance.tick_data_interfaces_pre_simulate(params.warmup_tick_delta);
                let _ = instance.tick(f64::from(params.warmup_tick_delta));
                instance.tick_data_interfaces_post_simulate(params.warmup_tick_delta);
                self.simulated_age += f64::from(params.warmup_tick_delta);
            }
        }
        self.system_instance = Some(instance);
        self.execution_state = ENiagaraExecutionState::Active;
        self.requested_execution_state = ENiagaraExecutionState::Active;
    }

    /// Initialize for a non-component owner with explicit initial transform and velocity overrides.
    pub fn initialize_without_component(
        &mut self,
        instance_id: u64,
        system: Arc<UNiagaraSystem>,
        initial_transform: FTransform,
        initial_owner_velocity: [f32; 3],
        params: FNiagaraControllerInitParams,
    ) {
        self.owner_velocity_override = initial_owner_velocity;
        self.initialize(instance_id, system, initial_transform, params);
    }

    /// Deactivate and drop the owned system instance.
    pub fn release(&mut self) {
        self.system_instance = None;
        self.execution_state = ENiagaraExecutionState::Complete;
        self.requested_execution_state = ENiagaraExecutionState::InactiveClear;
        self.emitter_materials.clear();
    }

    /// Return true when this controller holds a live system instance.
    pub fn is_valid(&self) -> bool {
        self.system_instance.is_some()
    }

    /// Return true if the underlying system asset revision advanced past our built instance.
    pub fn is_built_against_stale_system(&self, current_system_revision: u32) -> bool {
        self.is_valid() && self.built_system_revision != current_system_revision
    }

    /// Return mutable access to the system instance only when running in solo mode.
    pub fn get_solo_system_instance(&mut self) -> Option<&mut FNiagaraSystemInstance> {
        if self.b_is_solo {
            self.system_instance.as_mut()
        } else {
            None
        }
    }

    /// Return the unique instance identifier assigned during initialization.
    pub fn get_system_instance_id(&self) -> u64 {
        self.instance_id
    }

    /// Advance the controlled simulation by `tick_count` steps of `tick_delta_seconds`.
    pub fn advance_simulation(&mut self, tick_count: u32, tick_delta_seconds: f32) -> u32 {
        if self.b_is_paused || tick_delta_seconds <= 0.0 {
            return 0;
        }
        let Some(inst) = self.system_instance.as_mut() else {
            return 0;
        };
        let mut executed = 0u32;
        for _ in 0..tick_count {
            inst.tick_data_interfaces_pre_simulate(tick_delta_seconds);
            let alive = inst.tick(f64::from(tick_delta_seconds));
            inst.tick_data_interfaces_post_simulate(tick_delta_seconds);
            self.simulated_age += f64::from(tick_delta_seconds);
            executed += 1;
            if !alive && self.requested_execution_state != ENiagaraExecutionState::Active {
                self.execution_state = ENiagaraExecutionState::Complete;
                break;
            }
        }
        executed
    }

    /// Update a redirected user parameter override and mark override parameters dirty.
    pub fn set_variable(&mut self, name: &str, value: FNiagaraUserParameterValue) {
        self.override_parameters.set(name, value);
        self.b_needs_override_parameters_ticked = true;
    }

    /// Read back a user parameter override value by name.
    pub fn get_variable(&self, name: &str) -> Option<&FNiagaraUserParameterValue> {
        self.override_parameters.get(name)
    }

    /// Pause or resume the controlled simulation.
    pub fn set_paused(&mut self, b_paused: bool) {
        self.b_is_paused = b_paused;
    }

    /// Register or replace a material override for `(renderer_index, material_sub_index)`.
    pub fn set_material_override(&mut self, override_entry: FNiagaraMaterialOverride) {
        if let Some(existing) = self.emitter_materials.iter_mut().find(|m| {
            m.renderer_index == override_entry.renderer_index
                && m.material_sub_index == override_entry.material_sub_index
        }) {
            existing.material_id = override_entry.material_id;
        } else {
            self.emitter_materials.push(override_entry);
        }
        self.b_needs_update_emitter_materials = false;
    }

    /// Query the material override assigned to `(renderer_index, material_sub_index)`.
    pub fn get_material_override(
        &self,
        renderer_index: usize,
        material_sub_index: i32,
    ) -> Option<u64> {
        self.emitter_materials
            .iter()
            .find(|m| {
                m.renderer_index == renderer_index && m.material_sub_index == material_sub_index
            })
            .map(|m| m.material_id)
    }

    /// Return all unique material IDs currently referenced by emitter overrides.
    pub fn get_used_materials(&self) -> Vec<u64> {
        let mut out = Vec::with_capacity(self.emitter_materials.len());
        for m in &self.emitter_materials {
            if !out.contains(&m.material_id) {
                out.push(m.material_id);
            }
        }
        out
    }

    /// Return the GPU compute tick stage associated with this controller.
    pub fn get_gpu_compute_tick_stage(&self) -> ENiagaraGpuComputeTickStage {
        self.gpu_tick_stage
    }

    /// Return the configured owner velocity override for componentless instances.
    pub fn owner_velocity_override(&self) -> [f32; 3] {
        self.owner_velocity_override
    }

    /// Return current simulated age in seconds from the underlying system instance.
    pub fn get_age(&self) -> f64 {
        self.system_instance
            .as_ref()
            .map_or(0.0, |i| self.simulated_age.max(i.age()))
    }

    /// Return current tick behavior configured on this controller.
    pub fn get_tick_behavior(&self) -> ENiagaraTickBehavior {
        self.tick_behavior
    }

    /// Return random seed offset applied to this controller.
    pub fn random_seed_offset(&self) -> i32 {
        self.random_seed_offset
    }

    /// Return the current execution state.
    pub fn get_actual_execution_state(&self) -> ENiagaraExecutionState {
        self.execution_state
    }
}
