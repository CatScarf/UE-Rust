use std::sync::Arc;

use hashbrown::{HashMap, HashSet};

use ue_core::transform::FTransform;

use crate::FNiagaraSystemInstance;
use crate::UNiagaraSystem;
use crate::niagara_component_pool::ENCPoolMethod;
use crate::niagara_constants::PARAM_MAP_USER_STR;
use crate::niagara_scalability_manager::FNiagaraScalabilityHandle;
use crate::niagara_world_manager::FNiagaraWorldManager;

/// Occlusion query policy matching UE `ENiagaraOcclusionQueryMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraOcclusionQueryMode {
    #[default]
    Default,
    AlwaysEnabled,
    AlwaysDisabled,
}

/// Tick group selection policy matching UE `ENiagaraTickBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraTickBehavior {
    #[default]
    UsePrereqs,
    UseComponentTickGroup,
    ForceTickFirst,
    ForceTickLast,
}

/// Age advancement mode matching UE `ENiagaraAgeUpdateMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraAgeUpdateMode {
    #[default]
    TickDeltaTime,
    DesiredAge,
    DesiredAgeNoSeek,
}

/// Simulation execution state matching UE `ENiagaraExecutionState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraExecutionState {
    #[default]
    Active,
    Inactive,
    InactiveClear,
    Complete,
    Disabled,
}

/// Bitmask explaining why a `UNiagaraComponent` must tick in solo mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct ENiagaraSoloReason(pub u32);

impl ENiagaraSoloReason {
    pub const NONE: Self = Self(0);
    pub const FORCE_SOLO: Self = Self(1 << 0);
    pub const DESIRED_AGE: Self = Self(1 << 1);
    pub const CUSTOM_TIME_DILATION: Self = Self(1 << 2);
    pub const RENDERING_DISABLED: Self = Self(1 << 3);

    /// Return true when no solo-mode requirement bit is set.
    pub fn is_none(self) -> bool {
        self.0 == 0
    }

    /// Combine two solo-reason masks.
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Return true when every bit in `flag` is set.
    pub fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }
}

/// Typed user-parameter override value stored on `UNiagaraComponent`.
#[derive(Clone, Debug, PartialEq)]
pub enum FNiagaraUserParameterValue {
    Bool(bool),
    Int(i32),
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Color([f32; 4]),
    Quat([f32; 4]),
    ActorId(u64),
}

/// User-parameter override store with automatic `"User."` prefix redirection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraUserOverrideStore {
    values: HashMap<String, FNiagaraUserParameterValue>,
}

impl FNiagaraUserOverrideStore {
    /// Normalize a parameter name so it always carries the `"User."` namespace prefix.
    pub fn normalize_name(name: &str) -> String {
        if name.starts_with(PARAM_MAP_USER_STR) {
            name.to_string()
        } else {
            format!("{PARAM_MAP_USER_STR}{name}")
        }
    }

    /// Set or overwrite a redirected user parameter value.
    pub fn set(&mut self, name: &str, value: FNiagaraUserParameterValue) {
        self.values.insert(Self::normalize_name(name), value);
    }

    /// Look up a user parameter value accepting either `"Foo"` or `"User.Foo"`.
    pub fn get(&self, name: &str) -> Option<&FNiagaraUserParameterValue> {
        self.values.get(&Self::normalize_name(name))
    }

    /// Clear all stored parameter overrides.
    pub fn clear(&mut self) {
        self.values.clear();
    }

    /// Return the count of active override entries.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Return true when no parameter overrides are set.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// Runtime primitive component driving a `UNiagaraSystem` (`UNiagaraComponent`).
pub struct UNiagaraComponent {
    asset: Option<Arc<UNiagaraSystem>>,
    instance: Option<FNiagaraSystemInstance>,
    pub tick_behavior: ENiagaraTickBehavior,
    pub random_seed_offset: i32,
    pub override_parameters: FNiagaraUserOverrideStore,
    pub b_force_solo: bool,
    pub b_enable_gpu_compute_debug: bool,
    pub b_override_warmup_settings: bool,
    pub warmup_tick_count: i32,
    pub warmup_tick_delta: f32,
    pub age_update_mode: ENiagaraAgeUpdateMode,
    pub b_can_render_while_seeking: bool,
    pub b_lock_desired_age_delta_time_to_seek_delta: bool,
    pub b_is_seeking: bool,
    pub desired_age: f32,
    pub last_handled_desired_age: f32,
    pub seek_delta: f32,
    pub max_sim_time: f32,
    pub custom_time_dilation: f32,
    pub b_auto_destroy: bool,
    pub b_rendering_enabled: bool,
    pub b_auto_manage_attachment: bool,
    pub pooling_method: ENCPoolMethod,
    pub occlusion_query_mode: ENiagaraOcclusionQueryMode,
    execution_state: ENiagaraExecutionState,
    requested_execution_state: ENiagaraExecutionState,
    b_is_paused: bool,
    current_age: f32,
    disabled_emitters: HashSet<String>,
    scalability_handle: Option<FNiagaraScalabilityHandle>,
    pub b_released_to_pool: bool,
}

impl Default for UNiagaraComponent {
    /// Construct a Niagara component with UE default seeking, warmup, and execution state.
    fn default() -> Self {
        Self {
            asset: None,
            instance: None,
            tick_behavior: ENiagaraTickBehavior::UsePrereqs,
            random_seed_offset: 0,
            override_parameters: FNiagaraUserOverrideStore::default(),
            b_force_solo: false,
            b_enable_gpu_compute_debug: false,
            b_override_warmup_settings: false,
            warmup_tick_count: 0,
            warmup_tick_delta: 1.0 / 15.0,
            age_update_mode: ENiagaraAgeUpdateMode::TickDeltaTime,
            b_can_render_while_seeking: true,
            b_lock_desired_age_delta_time_to_seek_delta: true,
            b_is_seeking: false,
            desired_age: 0.0,
            last_handled_desired_age: 0.0,
            seek_delta: 1.0 / 30.0,
            max_sim_time: 1.0 / 30.0,
            custom_time_dilation: 1.0,
            b_auto_destroy: false,
            b_rendering_enabled: true,
            b_auto_manage_attachment: false,
            pooling_method: ENCPoolMethod::None,
            occlusion_query_mode: ENiagaraOcclusionQueryMode::Default,
            execution_state: ENiagaraExecutionState::Inactive,
            requested_execution_state: ENiagaraExecutionState::Inactive,
            b_is_paused: false,
            current_age: 0.0,
            disabled_emitters: HashSet::new(),
            scalability_handle: None,
            b_released_to_pool: false,
        }
    }
}

impl UNiagaraComponent {
    /// Create a Niagara component bound to the provided system asset.
    pub fn with_asset(asset: Arc<UNiagaraSystem>) -> Self {
        let mut comp = Self::default();
        comp.set_asset(Some(asset), true);
        comp
    }

    /// Assign or swap the backing `UNiagaraSystem` asset, optionally clearing parameter overrides.
    pub fn set_asset(
        &mut self,
        in_asset: Option<Arc<UNiagaraSystem>>,
        b_reset_existing_override_parameters: bool,
    ) {
        self.destroy_instance();
        if b_reset_existing_override_parameters {
            self.override_parameters.clear();
        }
        self.asset = in_asset;
    }

    /// Return the assigned system asset, if any.
    pub fn get_asset(&self) -> Option<&Arc<UNiagaraSystem>> {
        self.asset.as_ref()
    }

    /// Initialize a live `FNiagaraSystemInstance` from the assigned asset.
    pub fn initialize_system(&mut self) -> bool {
        let Some(asset) = self.asset.as_ref() else {
            return false;
        };
        let mut instance = FNiagaraSystemInstance::new(
            Arc::clone(asset),
            FTransform::identity(),
            true,
            self.b_auto_destroy,
        );
        instance.init_data_interfaces(0, None);
        self.instance = Some(instance);
        self.current_age = 0.0;
        self.last_handled_desired_age = 0.0;
        self.b_is_seeking = false;
        self.execution_state = ENiagaraExecutionState::Active;
        self.requested_execution_state = ENiagaraExecutionState::Active;
        true
    }

    /// Destroy the active system instance while keeping the component intact.
    pub fn destroy_instance(&mut self) {
        self.instance = None;
        self.current_age = 0.0;
        self.b_is_seeking = false;
        self.execution_state = ENiagaraExecutionState::InactiveClear;
        self.requested_execution_state = ENiagaraExecutionState::InactiveClear;
    }

    /// Activate the component, resetting the system instance when requested or uninitialized.
    pub fn activate(&mut self, b_reset: bool) {
        if b_reset || self.instance.is_none() {
            if !self.initialize_system() {
                return;
            }
            if self.b_override_warmup_settings
                && self.warmup_tick_count > 0
                && self.warmup_tick_delta > 0.0
            {
                for _ in 0..self.warmup_tick_count {
                    self.step_simulation(self.warmup_tick_delta);
                }
            }
        }
        self.b_is_paused = false;
        self.b_released_to_pool = false;
        self.execution_state = ENiagaraExecutionState::Active;
        self.requested_execution_state = ENiagaraExecutionState::Active;
    }

    /// Deactivate gracefully, letting existing particles finish their lifetimes.
    pub fn deactivate(&mut self) {
        self.requested_execution_state = ENiagaraExecutionState::Inactive;
        if self.execution_state == ENiagaraExecutionState::Active {
            self.execution_state = ENiagaraExecutionState::Inactive;
        }
    }

    /// Deactivate immediately and clear active simulation state.
    pub fn deactivate_immediate(&mut self) {
        self.requested_execution_state = ENiagaraExecutionState::InactiveClear;
        self.execution_state = ENiagaraExecutionState::Complete;
        self.b_is_seeking = false;
        self.instance = None;
    }

    /// Reset simulation age and re-activate the system instance.
    pub fn reset_system(&mut self) {
        self.activate(true);
    }

    /// Pause or resume simulation ticking.
    pub fn set_paused(&mut self, b_paused: bool) {
        self.b_is_paused = b_paused;
    }

    /// Return whether the component is currently paused.
    pub fn is_paused(&self) -> bool {
        self.b_is_paused
    }

    /// Return the current execution state.
    pub fn get_execution_state(&self) -> ENiagaraExecutionState {
        self.execution_state
    }

    /// Return the requested execution state.
    pub fn get_requested_execution_state(&self) -> ENiagaraExecutionState {
        self.requested_execution_state
    }

    /// Return true when the component has completed or has no active instance.
    pub fn is_complete(&self) -> bool {
        self.instance.is_none()
            || matches!(
                self.execution_state,
                ENiagaraExecutionState::Complete | ENiagaraExecutionState::Disabled
            )
    }

    /// Return the current simulated age in seconds.
    pub fn current_age(&self) -> f32 {
        self.current_age
    }

    /// Compute all reasons forcing this component into solo simulation mode.
    pub fn get_solo_reasons(&self) -> ENiagaraSoloReason {
        let mut reasons = ENiagaraSoloReason::NONE;
        if self.b_force_solo {
            reasons = reasons.union(ENiagaraSoloReason::FORCE_SOLO);
        }
        if !matches!(self.age_update_mode, ENiagaraAgeUpdateMode::TickDeltaTime) {
            reasons = reasons.union(ENiagaraSoloReason::DESIRED_AGE);
        }
        if (self.custom_time_dilation - 1.0).abs() > f32::EPSILON {
            reasons = reasons.union(ENiagaraSoloReason::CUSTOM_TIME_DILATION);
        }
        if !self.b_rendering_enabled {
            reasons = reasons.union(ENiagaraSoloReason::RENDERING_DISABLED);
        }
        reasons
    }

    /// Return true when any solo-mode requirement is active.
    pub fn requires_solo_mode(&self) -> bool {
        !self.get_solo_reasons().is_none()
    }

    /// Set the custom time dilation multiplier (clamped non-negative).
    pub fn set_custom_time_dilation(&mut self, dilation: f32) {
        self.custom_time_dilation = dilation.max(0.0);
    }

    /// Configure the desired age when using `DesiredAge` or `DesiredAgeNoSeek` modes.
    pub fn set_desired_age(&mut self, in_desired_age: f32) {
        self.desired_age = in_desired_age.max(0.0);
    }

    /// Configure the seek step delta (clamped positive).
    pub fn set_seek_delta(&mut self, in_seek_delta: f32) {
        self.seek_delta = in_seek_delta.max(1e-4);
    }

    /// Advance the component simulation for one frame according to `age_update_mode`.
    pub fn tick_component(&mut self, delta_time: f32) -> u32 {
        if self.b_is_paused || self.is_complete() {
            return 0;
        }
        let dilated_dt = if self.requires_solo_mode() {
            delta_time.max(0.0) * self.custom_time_dilation
        } else {
            delta_time.max(0.0)
        };

        match self.age_update_mode {
            ENiagaraAgeUpdateMode::TickDeltaTime => {
                if dilated_dt <= 0.0 {
                    return 0;
                }
                self.step_simulation(dilated_dt);
                1
            }
            ENiagaraAgeUpdateMode::DesiredAge => self.tick_desired_age(),
            ENiagaraAgeUpdateMode::DesiredAgeNoSeek => {
                let delta = (self.desired_age - self.last_handled_desired_age).max(0.0);
                self.last_handled_desired_age = self.desired_age;
                if delta <= 0.0 {
                    return 0;
                }
                let step = if self.b_lock_desired_age_delta_time_to_seek_delta {
                    self.seek_delta.min(delta)
                } else {
                    delta
                };
                self.step_simulation(step);
                1
            }
        }
    }

    /// Step simulation toward `desired_age` in `seek_delta` increments, resetting on rewind.
    fn tick_desired_age(&mut self) -> u32 {
        if self.desired_age + 1e-5 < self.current_age {
            let _ = self.initialize_system();
        }
        let step = self.seek_delta.max(1e-4);
        let max_steps = ((self.max_sim_time / step).ceil() as u32).max(1);
        let mut steps_run = 0u32;
        while self.current_age + 1e-5 < self.desired_age && steps_run < max_steps {
            let remaining = self.desired_age - self.current_age;
            let dt = if self.b_lock_desired_age_delta_time_to_seek_delta {
                step.min(remaining)
            } else {
                remaining.min(step)
            };
            self.step_simulation(dt);
            steps_run += 1;
        }
        self.b_is_seeking = self.current_age + 1e-5 < self.desired_age;
        self.last_handled_desired_age = self.current_age;
        steps_run
    }

    /// Execute one simulation sub-step on the underlying `FNiagaraSystemInstance`.
    fn step_simulation(&mut self, dt: f32) {
        if let Some(inst) = self.instance.as_mut() {
            inst.tick_data_interfaces_pre_simulate(dt);
            let alive = inst.tick(f64::from(dt));
            inst.tick_data_interfaces_post_simulate(dt);
            self.current_age += dt;
            if !alive && self.requested_execution_state != ENiagaraExecutionState::Active {
                self.execution_state = ENiagaraExecutionState::Complete;
            }
        }
    }

    /// Set a redirected boolean user parameter override.
    pub fn set_variable_bool(&mut self, name: &str, value: bool) {
        self.override_parameters
            .set(name, FNiagaraUserParameterValue::Bool(value));
    }

    /// Set a redirected integer user parameter override.
    pub fn set_variable_int(&mut self, name: &str, value: i32) {
        self.override_parameters
            .set(name, FNiagaraUserParameterValue::Int(value));
    }

    /// Set a redirected scalar float user parameter override.
    pub fn set_variable_float(&mut self, name: &str, value: f32) {
        self.override_parameters
            .set(name, FNiagaraUserParameterValue::Float(value));
    }

    /// Set a redirected 3D vector user parameter override.
    pub fn set_variable_vec3(&mut self, name: &str, value: [f32; 3]) {
        self.override_parameters
            .set(name, FNiagaraUserParameterValue::Vec3(value));
    }

    /// Set a redirected linear RGBA color user parameter override.
    pub fn set_variable_linear_color(&mut self, name: &str, value: [f32; 4]) {
        self.override_parameters
            .set(name, FNiagaraUserParameterValue::Color(value));
    }

    /// Enable or disable a named emitter on this component.
    pub fn set_emitter_enable(&mut self, emitter_name: &str, b_new_enable_state: bool) {
        if b_new_enable_state {
            self.disabled_emitters.remove(emitter_name);
        } else {
            self.disabled_emitters.insert(emitter_name.to_string());
        }
    }

    /// Return true when the named emitter is currently enabled on this component.
    pub fn is_emitter_enabled(&self, emitter_name: &str) -> bool {
        !self.disabled_emitters.contains(emitter_name)
    }

    /// Release this component back to its owning pool and clear active simulation state.
    pub fn release_to_pool(&mut self) {
        if !matches!(self.pooling_method, ENCPoolMethod::None) {
            self.deactivate_immediate();
            self.pooling_method = ENCPoolMethod::FreeInPool;
            self.b_released_to_pool = true;
        }
    }

    /// Prepare a pooled component for reuse with fresh overrides and active state.
    pub fn on_pooled_reuse(&mut self, new_pooling_method: ENCPoolMethod) {
        self.override_parameters.clear();
        self.disabled_emitters.clear();
        self.pooling_method = new_pooling_method;
        self.b_released_to_pool = false;
        self.b_is_paused = false;
    }

    /// Unregister from the world scalability manager if currently registered.
    pub fn unregister_with_scalability_manager(
        &mut self,
        world: &mut FNiagaraWorldManager,
        effect_type_id: u64,
    ) -> bool {
        if let Some(handle) = self.scalability_handle.take() {
            return world.unregister_with_scalability_manager(effect_type_id, handle);
        }
        false
    }

    /// Store the handle returned when registering this component with scalability management.
    pub fn set_scalability_handle(&mut self, handle: Option<FNiagaraScalabilityHandle>) {
        self.scalability_handle = handle;
    }

    /// Return immutable access to the active system instance, if initialized.
    pub fn system_instance(&self) -> Option<&FNiagaraSystemInstance> {
        self.instance.as_ref()
    }
}
