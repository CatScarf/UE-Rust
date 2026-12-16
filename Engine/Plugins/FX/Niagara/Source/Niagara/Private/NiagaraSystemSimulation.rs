use crate::compiled_data as compiled;
use crate::dataset::FNiagaraDataSet;
use crate::niagara_effect_type as effect_type;
use crate::script_execution::{
    ENiagaraSystemSimulationScript, FNiagaraScriptExecutionContext,
    FScriptExecutionConstantBufferTable,
};
use crate::{FNiagaraSystemInstance, UNiagaraSystem};
use slotmap::{SlotMap, new_key_type};
use std::sync::Arc;
use ue_core::transform::FVector;

new_key_type! {
    /// Generational key referencing an active instance inside `FNiagaraSystemSimulation`.
    pub struct FNiagaraSystemInstanceKey;
}

/// Minimum update delta applied on spawn frame matching `NiagaraSystemSimulation.cpp`.
pub const SPAWN_UPDATE_MIN_DELTA_SECONDS: f32 = 0.0001;
/// Default cap on fixed-tick substeps per engine frame matching `GNiagaraSystemSimulationMaxTickSubsteps`.
pub const DEFAULT_MAX_TICK_SUBSTEPS: i32 = 8;
/// Number of distinct lifecycle buckets in `FNiagaraSystemSimulation::SystemInstances`.
pub const NUM_SYSTEM_INSTANCE_STATES: usize = 5;

/// Lifecycle state bucket matching `ENiagaraSystemInstanceState`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraSystemInstanceState {
    #[default]
    None = 0,
    PendingSpawn = 1,
    Spawning = 2,
    Running = 3,
    Paused = 4,
}

/// Script/system execution state matching `ENiagaraExecutionState`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraExecutionState {
    #[default]
    Active = 0,
    Inactive = 1,
    InactiveClear = 2,
    Complete = 3,
    Disabled = 4,
}

/// Substep timing metadata matching `FNiagaraSystemSimulation::FTickInfo`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraSystemTickInfo {
    pub b_uses_fixed_tick: bool,
    pub engine_tick: f32,
    pub system_tick: f32,
    pub tick_count: i32,
    pub tick_number: i32,
    pub time_step_fraction: f32,
}

impl Default for FNiagaraSystemTickInfo {
    /// Construct neutral tick timing state.
    fn default() -> Self {
        Self {
            b_uses_fixed_tick: false,
            engine_tick: 0.0,
            system_tick: 0.0,
            tick_count: 1,
            tick_number: 0,
            time_step_fraction: 1.0,
        }
    }
}

/// Global scalar parameters written per simulation tick matching `FNiagaraGlobalParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraGlobalParameters {
    pub world_delta_time: f32,
    pub engine_delta_time: f32,
    pub engine_inverse_delta_time: f32,
    pub engine_time: f32,
    pub engine_real_time: f32,
    pub num_substeps: i32,
}

/// Fixed-timestep accumulator settings matching `UNiagaraSystem` fixed tick options.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraFixedTickSettings {
    pub b_has_fixed_tick_delta: bool,
    pub fixed_tick_delta_time: f32,
    pub max_tick_substeps: i32,
    pub max_delta_time: Option<f32>,
}

impl Default for FNiagaraFixedTickSettings {
    /// Construct variable-timestep defaults with `max_tick_substeps = 8`.
    fn default() -> Self {
        Self {
            b_has_fixed_tick_delta: false,
            fixed_tick_delta_time: 1.0 / 60.0,
            max_tick_substeps: DEFAULT_MAX_TICK_SUBSTEPS,
            max_delta_time: None,
        }
    }
}

/// Runtime bookkeeping slot for one `FNiagaraSystemInstance` managed by a system simulation.
pub struct FNiagaraManagedSystemSlot {
    pub instance: FNiagaraSystemInstance,
    pub state: ENiagaraSystemInstanceState,
    pub dataset_index: i32,
    pub list_index: usize,
    pub execution_state: ENiagaraExecutionState,
    pub age: f32,
    pub custom_time_dilation: f32,
    pub lod_distance: f32,
    pub time_without_render: f32,
    pub time_outside_view_frustum: f32,
    pub b_is_local_player_owned: bool,
    pub b_desired_pause: bool,
    pub b_culled_paused: bool,
    pub scalability: effect_type::FNiagaraScalabilityState,
}

impl FNiagaraManagedSystemSlot {
    /// Wrap a system instance in its initial `None` bookkeeping slot.
    fn new(instance: FNiagaraSystemInstance) -> Self {
        Self {
            instance,
            state: ENiagaraSystemInstanceState::None,
            dataset_index: -1,
            list_index: usize::MAX,
            execution_state: ENiagaraExecutionState::Active,
            age: 0.0,
            custom_time_dilation: 1.0,
            lod_distance: 0.0,
            time_without_render: 0.0,
            time_outside_view_frustum: 0.0,
            b_is_local_player_owned: false,
            b_desired_pause: false,
            b_culled_paused: false,
            scalability: effect_type::FNiagaraScalabilityState::default(),
        }
    }
}

/// Shared CPU simulation orchestrating spawning, updating, pausing, and scalability of a `UNiagaraSystem`.
pub struct FNiagaraSystemSimulation {
    pub system: Arc<UNiagaraSystem>,
    pub compiled_data: Arc<compiled::FNiagaraDataSetCompiledData>,
    pub main_data_set: FNiagaraDataSet,
    pub spawning_data_set: FNiagaraDataSet,
    pub paused_data_set: FNiagaraDataSet,
    pub system_spawn_exec_context: FNiagaraScriptExecutionContext,
    pub system_update_exec_context: FNiagaraScriptExecutionContext,
    pub b_has_spawn_bytecode: bool,
    pub b_has_update_bytecode: bool,
    pub instances: SlotMap<FNiagaraSystemInstanceKey, FNiagaraManagedSystemSlot>,
    pub state_lists: [Vec<FNiagaraSystemInstanceKey>; NUM_SYSTEM_INSTANCE_STATES],
    pub fixed_tick: FNiagaraFixedTickSettings,
    pub fixed_delta_tick_age: f32,
    pub tick_info: FNiagaraSystemTickInfo,
    pub global_parameters: FNiagaraGlobalParameters,
    pub b_can_execute: bool,
    pub b_is_solo: bool,
    pub b_in_spawn_phase: bool,
    pub b_bindings_initialized: bool,
}

impl FNiagaraSystemSimulation {
    /// Construct and initialize `MainDataSet`, `SpawningDataSet`, and `PausedDataSet`.
    pub fn new(system: Arc<UNiagaraSystem>, b_is_solo: bool) -> Self {
        let compiled_data = Arc::new(build_default_system_compiled_data());
        let mut main_data_set = FNiagaraDataSet::new();
        let mut spawning_data_set = FNiagaraDataSet::new();
        let mut paused_data_set = FNiagaraDataSet::new();
        main_data_set.init(Some(compiled_data.clone()), 2);
        spawning_data_set.init(Some(compiled_data.clone()), 2);
        paused_data_set.init(Some(compiled_data.clone()), 2);
        Self {
            system,
            compiled_data,
            main_data_set,
            spawning_data_set,
            paused_data_set,
            system_spawn_exec_context: FNiagaraScriptExecutionContext::new(
                ENiagaraSystemSimulationScript::Spawn,
            ),
            system_update_exec_context: FNiagaraScriptExecutionContext::new(
                ENiagaraSystemSimulationScript::Update,
            ),
            b_has_spawn_bytecode: false,
            b_has_update_bytecode: false,
            instances: SlotMap::with_key(),
            state_lists: std::array::from_fn(|_| Vec::new()),
            fixed_tick: FNiagaraFixedTickSettings::default(),
            fixed_delta_tick_age: 0.0,
            tick_info: FNiagaraSystemTickInfo::default(),
            global_parameters: FNiagaraGlobalParameters::default(),
            b_can_execute: true,
            b_is_solo,
            b_in_spawn_phase: false,
            b_bindings_initialized: false,
        }
    }

    /// Initialize VectorVM contexts for system spawn and update scripts when frozen context bytes are supplied.
    pub fn init_script_contexts(
        &mut self,
        spawn_context_data: Option<&[u8]>,
        update_context_data: Option<&[u8]>,
    ) -> Result<(), String> {
        if let Some(bytes) = spawn_context_data {
            self.system_spawn_exec_context.init(bytes)?;
            self.b_has_spawn_bytecode = true;
        }
        if let Some(bytes) = update_context_data {
            self.system_update_exec_context.init(bytes)?;
            self.b_has_update_bytecode = true;
        }
        self.b_bindings_initialized = true;
        Ok(())
    }

    /// Register a `FNiagaraSystemInstance` into `PendingSpawn` ready for the next spawn phase.
    pub fn add_system_instance(
        &mut self,
        instance: FNiagaraSystemInstance,
    ) -> Result<FNiagaraSystemInstanceKey, String> {
        let key = self
            .instances
            .insert(FNiagaraManagedSystemSlot::new(instance));
        self.set_instance_state(key, ENiagaraSystemInstanceState::PendingSpawn)?;
        Ok(key)
    }

    /// Detach an instance from all datasets and remove its generational handle.
    pub fn remove_system_instance(&mut self, key: FNiagaraSystemInstanceKey) -> bool {
        if !self.instances.contains_key(key) {
            return false;
        }
        let _ = self.set_instance_state(key, ENiagaraSystemInstanceState::None);
        self.instances.remove(key).is_some()
    }

    /// Return the slice of instance keys currently stored in `state`.
    pub fn get_system_instances(
        &self,
        state: ENiagaraSystemInstanceState,
    ) -> &[FNiagaraSystemInstanceKey] {
        &self.state_lists[state as usize]
    }

    /// Look up immutable runtime bookkeeping for `key`.
    pub fn get_instance_slot(
        &self,
        key: FNiagaraSystemInstanceKey,
    ) -> Option<&FNiagaraManagedSystemSlot> {
        self.instances.get(key)
    }

    /// Look up mutable runtime bookkeeping for `key`.
    pub fn get_instance_slot_mut(
        &mut self,
        key: FNiagaraSystemInstanceKey,
    ) -> Option<&mut FNiagaraManagedSystemSlot> {
        self.instances.get_mut(key)
    }

    /// Transition an instance across `PendingSpawn`, `Spawning`, `Running`, `Paused`, and `None`.
    pub fn set_instance_state(
        &mut self,
        key: FNiagaraSystemInstanceKey,
        new_state: ENiagaraSystemInstanceState,
    ) -> Result<(), String> {
        let curr_state = self
            .instances
            .get(key)
            .ok_or_else(|| "Invalid Niagara system instance handle".to_string())?
            .state;
        if curr_state == new_state {
            return Ok(());
        }
        match curr_state {
            ENiagaraSystemInstanceState::None => {
                if new_state != ENiagaraSystemInstanceState::PendingSpawn {
                    return Err("None instances can only enter PendingSpawn".into());
                }
                self.add_to_instance_list(key, new_state, -1);
            }
            ENiagaraSystemInstanceState::PendingSpawn => {
                self.remove_from_instance_list(key);
                match new_state {
                    ENiagaraSystemInstanceState::None => {}
                    ENiagaraSystemInstanceState::Running => {
                        let new_idx = Self::append_instance_to_dataset(&mut self.main_data_set)?;
                        self.add_to_instance_list(key, new_state, new_idx);
                    }
                    ENiagaraSystemInstanceState::Spawning => {
                        let new_idx =
                            Self::append_instance_to_dataset(&mut self.spawning_data_set)?;
                        self.add_to_instance_list(key, new_state, new_idx);
                    }
                    _ => return Err("Unsupported transition from PendingSpawn".into()),
                }
            }
            ENiagaraSystemInstanceState::Spawning => {
                let curr_ds_idx = self.instances[key].dataset_index;
                self.remove_from_instance_list(key);
                if new_state == ENiagaraSystemInstanceState::None {
                    Self::kill_dataset_instance(&mut self.spawning_data_set, curr_ds_idx);
                } else if new_state == ENiagaraSystemInstanceState::Running {
                    let new_idx = self.spawning_data_set.transfer_instance_to(
                        &mut self.main_data_set,
                        curr_ds_idx,
                        true,
                    );
                    self.add_to_instance_list(key, new_state, new_idx);
                } else {
                    return Err("Spawning instances can only enter None or Running".into());
                }
            }
            ENiagaraSystemInstanceState::Running => {
                let curr_ds_idx = self.instances[key].dataset_index;
                self.remove_from_instance_list(key);
                if new_state == ENiagaraSystemInstanceState::None {
                    Self::kill_dataset_instance(&mut self.main_data_set, curr_ds_idx);
                } else if new_state == ENiagaraSystemInstanceState::Paused {
                    let new_idx = self.main_data_set.transfer_instance_to(
                        &mut self.paused_data_set,
                        curr_ds_idx,
                        true,
                    );
                    self.add_to_instance_list(key, new_state, new_idx);
                } else {
                    return Err("Running instances can only enter None or Paused".into());
                }
            }
            ENiagaraSystemInstanceState::Paused => {
                let curr_ds_idx = self.instances[key].dataset_index;
                self.remove_from_instance_list(key);
                if new_state == ENiagaraSystemInstanceState::None {
                    Self::kill_dataset_instance(&mut self.paused_data_set, curr_ds_idx);
                } else if new_state == ENiagaraSystemInstanceState::Running {
                    let new_idx = self.paused_data_set.transfer_instance_to(
                        &mut self.main_data_set,
                        curr_ds_idx,
                        true,
                    );
                    self.add_to_instance_list(key, new_state, new_idx);
                } else {
                    return Err("Paused instances can only enter None or Running".into());
                }
            }
        }
        Ok(())
    }

    /// Pause or resume an active simulation instance matching `PauseInstance`.
    pub fn pause_instance(
        &mut self,
        key: FNiagaraSystemInstanceKey,
        pause: bool,
    ) -> Result<(), String> {
        let Some(slot) = self.instances.get_mut(key) else {
            return Err("Invalid Niagara system instance handle".into());
        };
        slot.b_desired_pause = pause;
        if pause && slot.state == ENiagaraSystemInstanceState::Running {
            self.set_instance_state(key, ENiagaraSystemInstanceState::Paused)?;
        } else if !pause
            && slot.state == ENiagaraSystemInstanceState::Paused
            && !slot.b_culled_paused
        {
            self.set_instance_state(key, ENiagaraSystemInstanceState::Running)?;
        }
        Ok(())
    }

    /// Populate global delta/engine timing parameters before spawning or ticking.
    pub fn setup_parameters_game_thread(&mut self, delta_seconds: f32) {
        self.global_parameters.world_delta_time = delta_seconds;
        self.global_parameters.engine_delta_time = delta_seconds;
        self.global_parameters.engine_inverse_delta_time = if delta_seconds > 0.0 {
            1.0 / delta_seconds
        } else {
            0.0
        };
        self.global_parameters.engine_time += delta_seconds;
        self.global_parameters.engine_real_time += delta_seconds;
        self.global_parameters.num_substeps = self.tick_info.tick_count.max(1);
    }

    /// Compute instance-specific clamped delta time applying `custom_time_dilation`.
    pub fn get_instance_delta_seconds(
        &self,
        key: FNiagaraSystemInstanceKey,
        unclamped_delta_seconds: f32,
    ) -> f32 {
        let dilation = if self.b_is_solo {
            1.0
        } else {
            self.instances
                .get(key)
                .map_or(1.0, |slot| slot.custom_time_dilation)
        };
        let mut delta = unclamped_delta_seconds * dilation;
        if !self.fixed_tick.b_has_fixed_tick_delta
            && let Some(max_dt) = self.fixed_tick.max_delta_time
        {
            delta = delta.clamp(0.0, max_dt);
        }
        delta
    }

    /// Advance the system simulation for one engine frame including fixed-timestep substepping.
    pub fn tick_game_thread(&mut self, delta_seconds: f32) -> Result<(), String> {
        if self.fixed_tick.b_has_fixed_tick_delta {
            let fixed_delta = self.fixed_tick.fixed_tick_delta_time;
            let budget = if fixed_delta > 0.0 {
                (self.fixed_delta_tick_age % fixed_delta) + delta_seconds
            } else {
                0.0
            };
            let ticks = if fixed_delta > 0.0 {
                (budget / fixed_delta)
                    .floor()
                    .max(0.0)
                    .min(self.fixed_tick.max_tick_substeps.max(0) as f32) as i32
            } else {
                0
            };
            self.tick_info = FNiagaraSystemTickInfo {
                b_uses_fixed_tick: true,
                engine_tick: delta_seconds,
                system_tick: fixed_delta,
                tick_count: ticks,
                tick_number: -1,
                time_step_fraction: 0.0,
            };
            for i in 0..ticks {
                self.tick_info.tick_number = i;
                self.tick_info.time_step_fraction = (i + 1) as f32 / ticks as f32;
                self.tick_game_thread_internal(fixed_delta)?;
            }
            self.fixed_delta_tick_age += delta_seconds;
            return Ok(());
        }
        self.tick_info = FNiagaraSystemTickInfo {
            b_uses_fixed_tick: false,
            engine_tick: delta_seconds,
            system_tick: delta_seconds,
            tick_count: 1,
            tick_number: 0,
            time_step_fraction: 1.0,
        };
        self.tick_game_thread_internal(delta_seconds)
    }

    /// Execute an explicit number of substeps mirroring `MultiTick_GameThread`.
    pub fn multi_tick_game_thread(
        &mut self,
        ticks_to_process: i32,
        delta_seconds_per_tick: f32,
    ) -> Result<bool, String> {
        if delta_seconds_per_tick <= 0.0 || ticks_to_process <= 0 {
            return Ok(false);
        }
        self.tick_info = FNiagaraSystemTickInfo {
            b_uses_fixed_tick: true,
            engine_tick: ticks_to_process as f32 * delta_seconds_per_tick,
            system_tick: delta_seconds_per_tick,
            tick_count: ticks_to_process,
            tick_number: -1,
            time_step_fraction: 0.0,
        };
        for i in 0..ticks_to_process {
            self.tick_info.tick_number = i;
            self.tick_info.time_step_fraction = (i + 1) as f32 / ticks_to_process as f32;
            self.tick_game_thread_internal(delta_seconds_per_tick)?;
            if self.fixed_tick.b_has_fixed_tick_delta {
                self.fixed_delta_tick_age += delta_seconds_per_tick;
            }
        }
        Ok(true)
    }

    /// Execute spawn phase on `PendingSpawn` instances and merge into `MainDataSet`.
    pub fn spawn_game_thread(&mut self, mut delta_seconds: f32) -> Result<(), String> {
        if self.state_lists[ENiagaraSystemInstanceState::PendingSpawn as usize].is_empty()
            || !self.b_can_execute
        {
            return Ok(());
        }
        self.b_in_spawn_phase = true;
        if self.fixed_tick.b_has_fixed_tick_delta {
            delta_seconds = self.fixed_tick.fixed_tick_delta_time;
        } else if let Some(max_dt) = self.fixed_tick.max_delta_time {
            delta_seconds = delta_seconds.clamp(0.0, max_dt);
        }
        self.setup_parameters_game_thread(delta_seconds);
        let pending = std::mem::take(
            &mut self.state_lists[ENiagaraSystemInstanceState::PendingSpawn as usize],
        );
        for key in pending {
            if let Some(slot) = self.instances.get_mut(key) {
                slot.list_index = usize::MAX;
                slot.state = ENiagaraSystemInstanceState::None;
                slot.instance.tick(0.0);
            }
            let new_idx = Self::append_instance_to_dataset(&mut self.spawning_data_set)?;
            self.add_to_instance_list(key, ENiagaraSystemInstanceState::Spawning, new_idx);
        }
        let spawn_count = self.state_lists[ENiagaraSystemInstanceState::Spawning as usize].len();
        if spawn_count > 0 {
            if self.b_has_spawn_bytecode {
                let constants = FScriptExecutionConstantBufferTable::default();
                self.system_spawn_exec_context.execute(
                    std::slice::from_mut(&mut self.spawning_data_set),
                    spawn_count as i32,
                    &constants,
                )?;
            } else {
                Self::write_default_state_to_buffer(
                    &mut self.spawning_data_set,
                    &self.state_lists[ENiagaraSystemInstanceState::Spawning as usize],
                    &self.instances,
                );
            }
            self.spawning_data_set
                .copy_to(&mut self.main_data_set, 0, -1, false);
            self.spawning_data_set.reset_buffers();
            let spawning = std::mem::take(
                &mut self.state_lists[ENiagaraSystemInstanceState::Spawning as usize],
            );
            for key in spawning {
                let ds_idx =
                    self.state_lists[ENiagaraSystemInstanceState::Running as usize].len() as i32;
                self.add_to_instance_list(key, ENiagaraSystemInstanceState::Running, ds_idx);
            }
        }
        self.b_in_spawn_phase = false;
        Ok(())
    }

    /// Evaluate scalability culling and significance for all managed instances from `camera_pos`.
    pub fn evaluate_scalability(&mut self, camera_pos: FVector, global_budget_use: f32) -> usize {
        let Some(effect_type) = self.system.effect_type.clone() else {
            return 0;
        };
        let active_total = (self.state_lists[ENiagaraSystemInstanceState::Running as usize].len()
            + self.state_lists[ENiagaraSystemInstanceState::Paused as usize].len())
            as i32;
        let keys: Vec<FNiagaraSystemInstanceKey> = self.state_lists
            [ENiagaraSystemInstanceState::Running as usize]
            .iter()
            .chain(self.state_lists[ENiagaraSystemInstanceState::Paused as usize].iter())
            .copied()
            .collect();
        let mut entries = Vec::with_capacity(keys.len());
        let mut states = Vec::with_capacity(keys.len());
        for &key in &keys {
            let slot = &mut self.instances[key];
            let pos = slot.instance.transform().translation;
            let dx = pos[0] - camera_pos[0];
            let dy = pos[1] - camera_pos[1];
            let dz = pos[2] - camera_pos[2];
            slot.lod_distance = (dx * dx + dy * dy + dz * dz).sqrt() as f32;
            let entry = effect_type::FNiagaraScalabilityManagedEntry {
                lod_distance: slot.lod_distance,
                preview_lod_distance: None,
                age: slot.age,
                time_without_render: slot.time_without_render,
                time_outside_view_frustum: slot.time_outside_view_frustum,
                system_instance_count: active_total,
                is_local_player_owned: slot.b_is_local_player_owned,
            };
            states.push(effect_type.evaluate_culling(&entry, active_total, global_budget_use));
            entries.push(entry);
        }
        let sys_data = [effect_type::FNiagaraScalabilitySystemData {
            b_needs_significance_for_active_or_dirty: true,
            b_needs_significance_for_culled: false,
        }];
        let mut sorted = Vec::new();
        effect_type.significance_handler.calculate_significance(
            &entries,
            &mut states,
            &sys_data,
            &mut sorted,
        );
        let mut culled = 0usize;
        for (idx, key) in keys.into_iter().enumerate() {
            let new_state = states[idx];
            if new_state.b_culled {
                culled += 1;
            }
            if let Some(slot) = self.instances.get_mut(key) {
                slot.scalability = new_state;
            }
            let _ = self.apply_cull_reaction(key, effect_type.cull_reaction, new_state.b_culled);
        }
        culled
    }

    /// Run one concurrent + finalize simulation tick matching `Tick_GameThread_Internal`.
    fn tick_game_thread_internal(&mut self, mut delta_seconds: f32) -> Result<(), String> {
        let has_running =
            !self.state_lists[ENiagaraSystemInstanceState::Running as usize].is_empty();
        let has_pending =
            !self.state_lists[ENiagaraSystemInstanceState::PendingSpawn as usize].is_empty();
        if (!has_running && !has_pending) || !self.b_can_execute {
            return Ok(());
        }
        let unclamped = delta_seconds;
        if let Some(max_dt) = self.fixed_tick.max_delta_time
            && !self.fixed_tick.b_has_fixed_tick_delta
        {
            delta_seconds = delta_seconds.clamp(0.0, max_dt);
            self.tick_info.system_tick = delta_seconds;
            if self.tick_info.engine_tick > 0.0 {
                self.tick_info.time_step_fraction = delta_seconds / self.tick_info.engine_tick;
            }
        }
        self.setup_parameters_game_thread(delta_seconds);
        let pending = self.state_lists[ENiagaraSystemInstanceState::PendingSpawn as usize].clone();
        let mut spawn_num = 0usize;
        for key in pending {
            if self.instances.contains_key(key) {
                self.set_instance_state(key, ENiagaraSystemInstanceState::Running)?;
                spawn_num += 1;
            }
        }
        self.tick_running_instances(unclamped, spawn_num)
    }

    /// Update running instances, invoke optional VectorVM update script, and sync ages to `MainDataSet`.
    fn tick_running_instances(
        &mut self,
        unclamped_delta: f32,
        spawn_num: usize,
    ) -> Result<(), String> {
        let running = self.state_lists[ENiagaraSystemInstanceState::Running as usize].clone();
        let total = running.len();
        let first_spawn_idx = total.saturating_sub(spawn_num);
        if self.b_has_update_bytecode && total > 0 {
            let constants = FScriptExecutionConstantBufferTable::default();
            self.system_update_exec_context.execute(
                std::slice::from_mut(&mut self.main_data_set),
                total as i32,
                &constants,
            )?;
        }
        let mut to_complete = Vec::new();
        for (idx, key) in running.iter().copied().enumerate() {
            let mut inst_dt = self.get_instance_delta_seconds(key, unclamped_delta);
            if idx >= first_spawn_idx {
                inst_dt = inst_dt.max(SPAWN_UPDATE_MIN_DELTA_SECONDS);
            }
            if let Some(slot) = self.instances.get_mut(key) {
                slot.age += inst_dt;
                let keep_alive = slot.instance.tick(f64::from(inst_dt));
                if !keep_alive || !slot.instance.active {
                    slot.execution_state = ENiagaraExecutionState::Complete;
                    if slot.instance.auto_destroy {
                        to_complete.push(key);
                    }
                }
            }
        }
        Self::write_default_state_to_buffer(
            &mut self.main_data_set,
            &self.state_lists[ENiagaraSystemInstanceState::Running as usize],
            &self.instances,
        );
        for key in to_complete {
            let _ = self.set_instance_state(key, ENiagaraSystemInstanceState::None);
        }
        Ok(())
    }

    /// Apply UE cull reaction transitions (`Deactivate`, `DeactivateImmediate`, `Resume`).
    fn apply_cull_reaction(
        &mut self,
        key: FNiagaraSystemInstanceKey,
        reaction: effect_type::ENiagaraCullReaction,
        culled: bool,
    ) -> Result<(), String> {
        let Some(slot) = self.instances.get_mut(key) else {
            return Ok(());
        };
        if culled {
            match reaction {
                effect_type::ENiagaraCullReaction::Deactivate
                | effect_type::ENiagaraCullReaction::DeactivateImmediate => {
                    slot.execution_state = ENiagaraExecutionState::InactiveClear;
                    slot.instance.active = false;
                }
                effect_type::ENiagaraCullReaction::DeactivateResume
                | effect_type::ENiagaraCullReaction::DeactivateImmediateResume => {
                    slot.b_culled_paused = true;
                    if slot.state == ENiagaraSystemInstanceState::Running {
                        self.set_instance_state(key, ENiagaraSystemInstanceState::Paused)?;
                    }
                }
            }
        } else if matches!(
            reaction,
            effect_type::ENiagaraCullReaction::DeactivateResume
                | effect_type::ENiagaraCullReaction::DeactivateImmediateResume
        ) {
            slot.b_culled_paused = false;
            if !slot.b_desired_pause && slot.state == ENiagaraSystemInstanceState::Paused {
                self.set_instance_state(key, ENiagaraSystemInstanceState::Running)?;
            }
        }
        Ok(())
    }

    /// Append one instance entry into `state` list and update slot metadata.
    fn add_to_instance_list(
        &mut self,
        key: FNiagaraSystemInstanceKey,
        state: ENiagaraSystemInstanceState,
        dataset_index: i32,
    ) {
        let list = &mut self.state_lists[state as usize];
        let list_index = list.len();
        list.push(key);
        if let Some(slot) = self.instances.get_mut(key) {
            slot.state = state;
            slot.list_index = list_index;
            slot.dataset_index = dataset_index;
        }
    }

    /// Swap-remove one instance from its current state list and fix the moved tail index.
    fn remove_from_instance_list(&mut self, key: FNiagaraSystemInstanceKey) {
        let Some(slot) = self.instances.get(key) else {
            return;
        };
        let state = slot.state;
        let idx = slot.list_index;
        let list = &mut self.state_lists[state as usize];
        if idx >= list.len() {
            return;
        }
        list.swap_remove(idx);
        if let Some(&moved_key) = list.get(idx)
            && let Some(moved_slot) = self.instances.get_mut(moved_key)
        {
            moved_slot.list_index = idx;
            moved_slot.dataset_index = idx as i32;
        }
        if let Some(slot) = self.instances.get_mut(key) {
            slot.state = ENiagaraSystemInstanceState::None;
            slot.list_index = usize::MAX;
            slot.dataset_index = -1;
        }
    }

    /// Grow the current frame buffer by one instance and return its index.
    fn append_instance_to_dataset(data_set: &mut FNiagaraDataSet) -> Result<i32, String> {
        let buf = data_set
            .get_current_data_mut()
            .ok_or_else(|| "Missing current simulation dataset buffer".to_string())?;
        let new_idx = buf.get_num_instances();
        if new_idx >= buf.get_num_instances_allocated() {
            buf.allocate(new_idx + 1, true);
        }
        buf.set_num_instances(new_idx + 1);
        Ok(new_idx as i32)
    }

    /// Swap-remove `index` from a dataset's current simulation buffer.
    fn kill_dataset_instance(data_set: &mut FNiagaraDataSet, index: i32) {
        if index >= 0
            && let Some(buf) = data_set.get_current_data_mut()
        {
            buf.kill_instance(index as u32);
        }
    }

    /// Synchronize slot `age` and `execution_state` into the SoA float/int dataset columns.
    fn write_default_state_to_buffer(
        data_set: &mut FNiagaraDataSet,
        keys: &[FNiagaraSystemInstanceKey],
        slots: &SlotMap<FNiagaraSystemInstanceKey, FNiagaraManagedSystemSlot>,
    ) {
        let Some(buf) = data_set.get_current_data_mut() else {
            return;
        };
        if buf.get_num_instances() < keys.len() as u32 {
            buf.allocate(keys.len() as u32, true);
            buf.set_num_instances(keys.len() as u32);
        }
        for (idx, &key) in keys.iter().enumerate() {
            let Some(slot) = slots.get(key) else {
                continue;
            };
            if let Some(ages) = buf.get_float_component_mut(0)
                && let Some(cell) = ages.get_mut(idx)
            {
                *cell = slot.age.to_bits();
            }
            if let Some(states) = buf.get_int32_component_mut(0)
                && let Some(cell) = states.get_mut(idx)
            {
                *cell = slot.execution_state as i32 as u32;
            }
        }
    }
}

/// Build the minimal default system dataset schema (`System.Age` float + `System.ExecutionState` int32).
fn build_default_system_compiled_data() -> compiled::FNiagaraDataSetCompiledData {
    let mut age_layout = compiled::FNiagaraVariableLayoutInfo::default();
    age_layout.layout_info = compiled::FNiagaraTypeLayoutInfo {
        float_components: 1,
        int32_components: 0,
        half_components: 0,
    };
    let _ = age_layout.set_float_component_start(0);
    let mut state_layout = compiled::FNiagaraVariableLayoutInfo::default();
    state_layout.layout_info = compiled::FNiagaraTypeLayoutInfo {
        float_components: 0,
        int32_components: 1,
        half_components: 0,
    };
    let _ = state_layout.set_int32_component_start(0);
    compiled::FNiagaraDataSetCompiledData {
        variables: vec![
            compiled::FNiagaraVariableBase {
                name: "System.Age".to_string(),
                type_name: "float".to_string(),
                layout_info: age_layout.layout_info,
            },
            compiled::FNiagaraVariableBase {
                name: "System.ExecutionState".to_string(),
                type_name: "int32".to_string(),
                layout_info: state_layout.layout_info,
            },
        ],
        variable_layouts: vec![age_layout, state_layout],
        id: compiled::FNiagaraDataSetID {
            name: "System".to_string(),
        },
        total_float_components: 1,
        total_int32_components: 1,
        total_half_components: 0,
        requires_persistent_ids: false,
        sim_target: compiled::ENiagaraSimTarget::CPUSim,
    }
}
