use crate::compiled_data::FNiagaraVariableBase;

/// Iteration source used by a simulation stage.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraIterationSource {
    #[default]
    Particles,
    DataInterface,
    DirectSet,
}

/// Behavior controlling when a data-interface stage executes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSimStageExecuteBehavior {
    #[default]
    Always,
    OnSimulationReset,
    NotOnSimulationReset,
}

/// Dispatch dimensionality for direct and data-interface stages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraGpuDispatchType {
    #[default]
    OneD,
    TwoD,
    ThreeD,
}

/// Element-count interpretation for direct dispatch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDirectDispatchElementType {
    #[default]
    NumThreads,
    NumGroups,
}

/// Compile-time description of one simulation stage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraSimulationStageCompilationData {
    pub stage_guid: [u32; 4],
    pub stage_name: String,
    pub enabled_binding: String,
    pub element_count: [i32; 3],
    pub element_count_x_binding: String,
    pub element_count_y_binding: String,
    pub element_count_z_binding: String,
    pub num_iterations: u32,
    pub num_iterations_binding: String,
    pub iteration_source_type: ENiagaraIterationSource,
    pub iteration_data_interface: String,
    pub iteration_direct_binding: String,
    pub execute_behavior: ENiagaraSimStageExecuteBehavior,
    pub partial_particle_update: bool,
    pub b_particle_iteration_state_enabled: bool,
    pub particle_iteration_state_binding: String,
    pub particle_iteration_state_range: [i32; 2],
    pub b_gpu_dispatch_force_linear: bool,
    pub direct_dispatch_type: ENiagaraGpuDispatchType,
    pub direct_dispatch_element_type: ENiagaraDirectDispatchElementType,
    pub b_override_gpu_dispatch_num_threads: bool,
    pub override_gpu_dispatch_num_threads: [i32; 3],
    pub override_gpu_dispatch_num_threads_x_binding: FNiagaraVariableBase,
    pub override_gpu_dispatch_num_threads_y_binding: FNiagaraVariableBase,
    pub override_gpu_dispatch_num_threads_z_binding: FNiagaraVariableBase,
}
