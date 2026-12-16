use crate::niagara_data_interface_rw::INDEX_NONE_U32;
use crate::niagara_gpu_instance_count_manager::FNiagaraGPUInstanceCountManager;
use crate::niagara_script_execution_parameter_store::FNiagaraScriptExecutionParameterStore;
use crate::simulation_stage_compile_data::ENiagaraIterationSource;

/// Shader parameter struct alignment in bytes matching `SHADER_PARAMETER_STRUCT_ALIGNMENT`.
pub const SHADER_PARAMETER_STRUCT_ALIGNMENT: usize = 16;

/// Stage metadata subset inspected by `FNiagaraComputeExecutionContext`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FComputeStageMetaData {
    pub iteration_source_type: ENiagaraIterationSource,
    pub iteration_data_interface: String,
    pub output_destinations: Vec<String>,
    pub input_data_interfaces: Vec<String>,
}

/// GPU emitter readback metadata matching `FNiagaraEmitterInstanceReadback`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraEmitterInstanceReadback {
    pub gpu_count_offset: u32,
}

impl Default for FNiagaraEmitterInstanceReadback {
    /// Construct an unbound readback offset (`INDEX_NONE_U32`).
    fn default() -> Self {
        Self {
            gpu_count_offset: INDEX_NONE_U32,
        }
    }
}

/// Packed GPU execution constant-buffer output matching `FNiagaraComputeInstanceData` external params.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FComputeConstantBufferOutput {
    pub external_param_data_size: usize,
    pub external_param_data: Vec<u8>,
}

/// GPU compute execution context matching UE `FNiagaraComputeExecutionContext`.
#[derive(Clone, Debug)]
pub struct FNiagaraComputeExecutionContext {
    pub sim_stage_meta_data: Vec<FComputeStageMetaData>,
    pub combined_param_store: FNiagaraScriptExecutionParameterStore,
    pub di_class_names: Vec<String>,
    pub bound_di_class_names: Vec<String>,
    pub has_interpolation_parameters: bool,
    pub interfaces_dirty: bool,
    pub position_data_dirty: bool,
    pub current_num_instances: u32,
    pub count_offset_rt: u32,
    pub emitter_instance_readback: FNiagaraEmitterInstanceReadback,
    pub data_to_render_id: Option<u64>,
    pub translucent_data_to_render_id: Option<u64>,
    pub multi_view_previous_data_to_render_id: Option<u64>,
}

impl Default for FNiagaraComputeExecutionContext {
    /// Construct an empty GPU compute execution context.
    fn default() -> Self {
        Self {
            sim_stage_meta_data: Vec::new(),
            combined_param_store: FNiagaraScriptExecutionParameterStore::default(),
            di_class_names: Vec::new(),
            bound_di_class_names: Vec::new(),
            has_interpolation_parameters: false,
            interfaces_dirty: false,
            position_data_dirty: false,
            current_num_instances: 0,
            count_offset_rt: INDEX_NONE_U32,
            emitter_instance_readback: FNiagaraEmitterInstanceReadback::default(),
            data_to_render_id: None,
            translucent_data_to_render_id: None,
            multi_view_previous_data_to_render_id: None,
        }
    }
}

impl FNiagaraComputeExecutionContext {
    /// Initialize expected DI classes, stage metadata, and interpolation flag matching `InitParams`.
    pub fn init_params(
        &mut self,
        stage_meta_data: Vec<FComputeStageMetaData>,
        expected_di_class_names: Vec<String>,
        has_interpolation_parameters: bool,
    ) {
        self.sim_stage_meta_data = stage_meta_data;
        self.di_class_names = expected_di_class_names;
        self.has_interpolation_parameters = has_interpolation_parameters;
    }

    /// Return true if `source_di_name` is an output destination for `stage_index` (`IsOutputStage`).
    pub fn is_output_stage(&self, source_di_name: &str, stage_index: usize) -> bool {
        if source_di_name.is_empty() {
            return false;
        }
        self.sim_stage_meta_data
            .get(stage_index)
            .is_some_and(|m| m.output_destinations.iter().any(|n| n == source_di_name))
    }

    /// Return true if `source_di_name` is an input DI for `stage_index` (`IsInputStage`).
    pub fn is_input_stage(&self, source_di_name: &str, stage_index: usize) -> bool {
        if source_di_name.is_empty() {
            return false;
        }
        self.sim_stage_meta_data
            .get(stage_index)
            .is_some_and(|m| m.input_data_interfaces.iter().any(|n| n == source_di_name))
    }

    /// Return true if `source_di_name` is the iteration DI for `stage_index` (`IsIterationStage`).
    pub fn is_iteration_stage(&self, source_di_name: &str, stage_index: usize) -> bool {
        if source_di_name.is_empty() {
            return false;
        }
        self.sim_stage_meta_data.get(stage_index).is_some_and(|m| {
            m.iteration_source_type == ENiagaraIterationSource::DataInterface
                && m.iteration_data_interface == source_di_name
        })
    }

    /// Locate the iteration proxy index matching `stage_index` (`FindIterationInterface`).
    pub fn find_iteration_interface(
        &self,
        proxy_source_names: &[&str],
        stage_index: usize,
    ) -> Option<usize> {
        let meta = self.sim_stage_meta_data.get(stage_index)?;
        if meta.iteration_source_type != ENiagaraIterationSource::DataInterface {
            return None;
        }
        proxy_source_names
            .iter()
            .position(|&name| name == meta.iteration_data_interface)
    }

    /// Mark bound data interfaces dirty matching `DirtyDataInterfaces`.
    pub fn dirty_data_interfaces(&mut self) {
        self.interfaces_dirty = true;
    }

    /// Validate bound DI class types against compiled expectations and flush store matching `Tick`.
    pub fn tick(&mut self) -> Result<(), String> {
        if self.interfaces_dirty {
            if self.di_class_names.len() != self.bound_di_class_names.len() {
                return Err(format!(
                    "GPU Execution Context DI count mismatch: expected {}, got {}",
                    self.di_class_names.len(),
                    self.bound_di_class_names.len()
                ));
            }
            for (i, (expected, actual)) in self
                .di_class_names
                .iter()
                .zip(&self.bound_di_class_names)
                .enumerate()
            {
                if expected != actual {
                    return Err(format!(
                        "GPU Execution Context DI({i}) class mismatch: expected {expected}, got {actual}"
                    ));
                }
            }
            self.position_data_dirty = false;
            self.interfaces_dirty = false;
        }
        Ok(())
    }

    /// Copy current parameters into previous parameters when interpolated spawn is active (`PostTick`).
    pub fn post_tick(&mut self) {
        if self.has_interpolation_parameters {
            let sz = self.combined_param_store.parameter_size;
            if self.combined_param_store.parameter_data.len() >= sz * 2 {
                self.combined_param_store
                    .parameter_data
                    .copy_within(0..sz, sz);
            }
        }
    }

    /// Free GPU instance count offset and clear render buffers matching `ResetInternal`.
    pub fn reset_internal(&mut self, count_manager: Option<&mut FNiagaraGPUInstanceCountManager>) {
        if let Some(mgr) = count_manager {
            mgr.free_entry(&mut self.count_offset_rt);
        }
        self.current_num_instances = 0;
        self.count_offset_rt = INDEX_NONE_U32;
        self.emitter_instance_readback.gpu_count_offset = INDEX_NONE_U32;
        self.set_data_to_render(None);
    }

    /// Set render buffer handle and release matching translucent read ref (`SetDataToRender`).
    pub fn set_data_to_render(&mut self, data_id: Option<u64>) {
        self.data_to_render_id = data_id;
        if self.translucent_data_to_render_id.is_some() {
            self.translucent_data_to_render_id = None;
        }
    }

    /// Set translucent render buffer handle matching `SetTranslucentDataToRender`.
    pub fn set_translucent_data_to_render(&mut self, data_id: Option<u64>) {
        self.translucent_data_to_render_id = data_id;
    }

    /// Return 16-byte aligned external parameter constant buffer size matching `GetConstantBufferSize`.
    pub fn get_constant_buffer_size(&self) -> usize {
        let raw = self.combined_param_store.parameter_size;
        (raw + SHADER_PARAMETER_STRUCT_ALIGNMENT - 1) & !(SHADER_PARAMETER_STRUCT_ALIGNMENT - 1)
    }

    /// Pack current (and previous when interpolated) parameters into a constant buffer (`WriteConstantBufferInstanceData`).
    pub fn write_constant_buffer_instance_data(&self) -> FComputeConstantBufferOutput {
        let interp_factor = if self.has_interpolation_parameters {
            2
        } else {
            1
        };
        let cb_size = self.get_constant_buffer_size();
        let total_size = interp_factor * cb_size;
        let src_size = self.combined_param_store.parameter_size;
        let param_bytes = &self.combined_param_store.parameter_data;

        let mut out = vec![0u8; total_size];
        let copy_len = src_size.min(param_bytes.len()).min(cb_size);
        out[..copy_len].copy_from_slice(&param_bytes[..copy_len]);

        if self.has_interpolation_parameters && param_bytes.len() >= src_size.saturating_mul(2) {
            let prev_copy = src_size.min(cb_size);
            out[cb_size..cb_size + prev_copy]
                .copy_from_slice(&param_bytes[src_size..src_size + prev_copy]);
        }

        FComputeConstantBufferOutput {
            external_param_data_size: total_size,
            external_param_data: out,
        }
    }
}
