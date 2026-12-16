use std::collections::BTreeMap;

use ue_core::transform::FTransform;

/// Deferred variable value forwarded through `FNiagaraSystemInstanceControllerAccess`.
#[derive(Clone, Debug, PartialEq)]
pub enum FDeferredNiagaraVariableValue {
    Bool(bool),
    Int32(i32),
    Float(f32),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vector([f64; 3]),
    LinearColor([f32; 4]),
    Object(u64),
    Material(u64),
    Texture(u64),
    StaticMesh(u64),
    RenderTarget(u64),
}

/// Runtime controller facade manipulated by `FNiagaraSystemInstanceControllerAccess`.
#[derive(Clone, Debug)]
pub struct FNiagaraControllerAccessState {
    pub has_active_instance: bool,
    pub system_name: String,
    pub built_against_stale_system: bool,
    pub owner_world_transform: FTransform,
    pub owner_world_velocity: [f64; 3],
    pub used_materials: Vec<u64>,
    pub total_bytes_used: usize,
    pub render_dynamic_data_sent: u32,
    pub post_tick_renderers_count: u32,
    pub renderers_complete_count: u32,
    pub deferred_variables: BTreeMap<String, FDeferredNiagaraVariableValue>,
}

impl Default for FNiagaraControllerAccessState {
    /// Construct an inactive controller access state with identity world transform.
    fn default() -> Self {
        Self {
            has_active_instance: false,
            system_name: String::new(),
            built_against_stale_system: false,
            owner_world_transform: FTransform::identity(),
            owner_world_velocity: [0.0; 3],
            used_materials: Vec::new(),
            total_bytes_used: 0,
            render_dynamic_data_sent: 0,
            post_tick_renderers_count: 0,
            renderers_complete_count: 0,
            deferred_variables: BTreeMap::new(),
        }
    }
}

/// Static access facade matching UE `FNiagaraSystemInstanceControllerAccess`.
pub struct FNiagaraSystemInstanceControllerAccess;

impl FNiagaraSystemInstanceControllerAccess {
    /// Allocate a new uninitialized controller state matching `Create`.
    pub fn create() -> FNiagaraControllerAccessState {
        FNiagaraControllerAccessState::default()
    }

    /// Initialize controller when no active instance is held (`Initialize`).
    pub fn initialize(
        controller: &mut FNiagaraControllerAccessState,
        system_name: impl Into<String>,
        owner_world_transform: FTransform,
        owner_world_velocity: [f64; 3],
    ) -> bool {
        if controller.has_active_instance {
            return false;
        }
        controller.has_active_instance = true;
        controller.system_name = system_name.into();
        controller.owner_world_transform = owner_world_transform;
        controller.owner_world_velocity = owner_world_velocity;
        controller.built_against_stale_system = false;
        true
    }

    /// Release active system instance matching `Release`.
    pub fn release(controller: &mut FNiagaraControllerAccessState) {
        controller.has_active_instance = false;
        controller.deferred_variables.clear();
    }

    /// Return whether controller was built against a stale system (`IsBuiltAgainstStaleSystem`).
    pub fn is_built_against_stale_system(controller: &FNiagaraControllerAccessState) -> bool {
        controller.built_against_stale_system
    }

    /// Forward render dynamic data upload matching `SendRenderDynamicData`.
    pub fn send_render_dynamic_data(controller: &mut FNiagaraControllerAccessState) {
        controller.render_dynamic_data_sent += 1;
    }

    /// Forward post-tick renderer callback matching `PostTickRenderers`.
    pub fn post_tick_renderers(controller: &mut FNiagaraControllerAccessState) {
        controller.post_tick_renderers_count += 1;
    }

    /// Notify renderers complete matching `NotifyRenderersComplete`.
    pub fn notify_renderers_complete(controller: &mut FNiagaraControllerAccessState) {
        controller.renderers_complete_count += 1;
    }

    /// Copy used material IDs matching `GetUsedMaterials`.
    pub fn get_used_materials(controller: &FNiagaraControllerAccessState) -> Vec<u64> {
        controller.used_materials.clone()
    }

    /// Return total memory used in bytes matching `GetTotalBytesUsed`.
    pub fn get_total_bytes_used(controller: &FNiagaraControllerAccessState) -> usize {
        controller.total_bytes_used
    }

    /// Enqueue a deferred variable override matching `SetVariableDeferred`.
    pub fn set_variable_deferred(
        controller: &mut FNiagaraControllerAccessState,
        name: impl Into<String>,
        value: FDeferredNiagaraVariableValue,
    ) {
        controller.deferred_variables.insert(name.into(), value);
    }

    /// Narrow `f64` to `f32` and enqueue deferred float override (`SetVariableDeferred(double)`).
    pub fn set_variable_deferred_double(
        controller: &mut FNiagaraControllerAccessState,
        name: impl Into<String>,
        value: f64,
    ) {
        Self::set_variable_deferred(
            controller,
            name,
            FDeferredNiagaraVariableValue::Float(value as f32),
        );
    }
}
