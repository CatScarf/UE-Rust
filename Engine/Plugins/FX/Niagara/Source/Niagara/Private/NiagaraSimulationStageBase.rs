use crate::compiled_data::FNiagaraVariableBase;
use crate::simulation_stage_compile_data::{
    ENiagaraDirectDispatchElementType, ENiagaraGpuDispatchType, ENiagaraIterationSource,
    ENiagaraSimStageExecuteBehavior, FNiagaraSimulationStageCompilationData,
};

/// Attribute binding used by simulation stages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVariableAttributeBinding {
    pub bound_variable: FNiagaraVariableBase,
}

/// Data interface binding used by simulation stages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVariableDataInterfaceBinding {
    pub bound_variable: FNiagaraVariableBase,
}

/// Parameter binding and default value for a stage setting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParameterBindingWithValue {
    pub resolved_parameter: String,
    pub aliased_parameter: String,
    pub default_value: i32,
}

/// Base data shared by all simulation stages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraSimulationStageBase {
    pub script_name: String,
    pub simulation_stage_name: String,
    pub b_enabled: bool,
}

impl Default for FNiagaraSimulationStageBase {
    /// Create an enabled simulation stage.
    fn default() -> Self {
        Self {
            script_name: String::new(),
            simulation_stage_name: String::new(),
            b_enabled: true,
        }
    }
}

impl FNiagaraSimulationStageBase {
    /// The default stage name used for particle spawn and update.
    pub const PARTICLE_SPAWN_UPDATE_NAME: &'static str = "ParticleSpawnUpdate";

    /// Enable or disable the simulation stage.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.b_enabled = enabled;
    }

    /// Return whether the stage is enabled.
    pub fn is_enabled(&self) -> bool {
        self.b_enabled
    }
}

/// Generic simulation stage configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraSimulationStageGeneric {
    pub base: FNiagaraSimulationStageBase,
    pub enabled_binding: FNiagaraVariableAttributeBinding,
    pub iteration_source: ENiagaraIterationSource,
    pub num_iterations: FNiagaraParameterBindingWithValue,
    pub execute_behavior: ENiagaraSimStageExecuteBehavior,
    pub b_disable_partial_particle_update: bool,
    pub data_interface: FNiagaraVariableDataInterfaceBinding,
    pub b_particle_iteration_state_enabled: bool,
    pub particle_iteration_state_binding: FNiagaraVariableAttributeBinding,
    pub particle_iteration_state_range: [i32; 2],
    pub b_gpu_dispatch_force_linear: bool,
    pub b_override_gpu_dispatch_num_threads: bool,
    pub override_gpu_dispatch_num_threads_x: FNiagaraParameterBindingWithValue,
    pub override_gpu_dispatch_num_threads_y: FNiagaraParameterBindingWithValue,
    pub override_gpu_dispatch_num_threads_z: FNiagaraParameterBindingWithValue,
    pub direct_dispatch_type: ENiagaraGpuDispatchType,
    pub direct_dispatch_element_type: ENiagaraDirectDispatchElementType,
    pub element_count_x: FNiagaraParameterBindingWithValue,
    pub element_count_y: FNiagaraParameterBindingWithValue,
    pub element_count_z: FNiagaraParameterBindingWithValue,
}

impl Default for FNiagaraSimulationStageGeneric {
    /// Create a particle-iterating stage with default dispatch settings.
    fn default() -> Self {
        Self {
            base: FNiagaraSimulationStageBase::default(),
            enabled_binding: FNiagaraVariableAttributeBinding::default(),
            iteration_source: ENiagaraIterationSource::Particles,
            num_iterations: FNiagaraParameterBindingWithValue {
                default_value: 1,
                ..FNiagaraParameterBindingWithValue::default()
            },
            execute_behavior: ENiagaraSimStageExecuteBehavior::Always,
            b_disable_partial_particle_update: false,
            data_interface: FNiagaraVariableDataInterfaceBinding::default(),
            b_particle_iteration_state_enabled: false,
            particle_iteration_state_binding: FNiagaraVariableAttributeBinding {
                bound_variable: FNiagaraVariableBase {
                    name: "Particles.StateIndex".into(),
                    type_name: "Int".into(),
                    ..FNiagaraVariableBase::default()
                },
            },
            particle_iteration_state_range: [0, 0],
            b_gpu_dispatch_force_linear: false,
            b_override_gpu_dispatch_num_threads: false,
            override_gpu_dispatch_num_threads_x: FNiagaraParameterBindingWithValue {
                default_value: 64,
                ..FNiagaraParameterBindingWithValue::default()
            },
            override_gpu_dispatch_num_threads_y: FNiagaraParameterBindingWithValue {
                default_value: 1,
                ..FNiagaraParameterBindingWithValue::default()
            },
            override_gpu_dispatch_num_threads_z: FNiagaraParameterBindingWithValue {
                default_value: 1,
                ..FNiagaraParameterBindingWithValue::default()
            },
            direct_dispatch_type: ENiagaraGpuDispatchType::OneD,
            direct_dispatch_element_type: ENiagaraDirectDispatchElementType::NumThreads,
            element_count_x: FNiagaraParameterBindingWithValue::default(),
            element_count_y: FNiagaraParameterBindingWithValue::default(),
            element_count_z: FNiagaraParameterBindingWithValue::default(),
        }
    }
}

impl FNiagaraSimulationStageGeneric {
    /// Build the compile-time stage description consumed by the runtime.
    pub fn fill_compilation_data(
        &self,
        stage_guid: [u32; 4],
    ) -> FNiagaraSimulationStageCompilationData {
        let mut data = FNiagaraSimulationStageCompilationData {
            stage_guid,
            stage_name: self.base.simulation_stage_name.clone(),
            enabled_binding: self.enabled_binding.bound_variable.name.clone(),
            element_count: [
                self.element_count_x.default_value,
                self.element_count_y.default_value,
                self.element_count_z.default_value,
            ],
            element_count_x_binding: self.element_count_x.resolved_parameter.clone(),
            element_count_y_binding: self.element_count_y.resolved_parameter.clone(),
            element_count_z_binding: self.element_count_z.resolved_parameter.clone(),
            num_iterations: self.num_iterations.default_value.max(0) as u32,
            num_iterations_binding: self.num_iterations.resolved_parameter.clone(),
            iteration_source_type: self.iteration_source,
            iteration_data_interface: if self.iteration_source
                == ENiagaraIterationSource::DataInterface
            {
                self.data_interface.bound_variable.name.clone()
            } else {
                String::new()
            },
            iteration_direct_binding: String::new(),
            execute_behavior: self.execute_behavior,
            partial_particle_update: !self.b_disable_partial_particle_update,
            b_particle_iteration_state_enabled: self.b_particle_iteration_state_enabled,
            particle_iteration_state_binding: String::new(),
            particle_iteration_state_range: self.particle_iteration_state_range,
            b_gpu_dispatch_force_linear: self.b_gpu_dispatch_force_linear,
            direct_dispatch_type: self.direct_dispatch_type,
            direct_dispatch_element_type: self.direct_dispatch_element_type,
            b_override_gpu_dispatch_num_threads: self.b_override_gpu_dispatch_num_threads,
            override_gpu_dispatch_num_threads: [
                self.override_gpu_dispatch_num_threads_x.default_value,
                self.override_gpu_dispatch_num_threads_y.default_value,
                self.override_gpu_dispatch_num_threads_z.default_value,
            ],
            override_gpu_dispatch_num_threads_x_binding: FNiagaraVariableBase {
                name: self
                    .override_gpu_dispatch_num_threads_x
                    .aliased_parameter
                    .clone(),
                ..FNiagaraVariableBase::default()
            },
            override_gpu_dispatch_num_threads_y_binding: FNiagaraVariableBase {
                name: self
                    .override_gpu_dispatch_num_threads_y
                    .aliased_parameter
                    .clone(),
                ..FNiagaraVariableBase::default()
            },
            override_gpu_dispatch_num_threads_z_binding: FNiagaraVariableBase {
                name: self
                    .override_gpu_dispatch_num_threads_z
                    .aliased_parameter
                    .clone(),
                ..FNiagaraVariableBase::default()
            },
        };
        if self.b_particle_iteration_state_enabled {
            let mut attribute_name = self
                .particle_iteration_state_binding
                .bound_variable
                .name
                .clone();
            if let Some(stripped) = attribute_name.strip_prefix("Particles.") {
                attribute_name = stripped.to_string();
            }
            data.particle_iteration_state_binding = attribute_name;
        }
        data
    }
}

/// CPU-side simulation stage configuration wrapper.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimulationStage {
    pub generic: FNiagaraSimulationStageGeneric,
}

impl FNiagaraSimulationStage {
    /// Create a generic simulation stage.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build the compile-time stage description.
    pub fn fill_compilation_data(
        &self,
        stage_guid: [u32; 4],
    ) -> FNiagaraSimulationStageCompilationData {
        self.generic.fill_compilation_data(stage_guid)
    }
}
