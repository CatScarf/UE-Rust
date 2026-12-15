use crate::dataset::FNiagaraDataSet;
use crate::vector_vm::runtime::{self, EContextDataVerification};
use crate::vector_vm::types::{FVectorVMExecContext, FVectorVMExecInternal, FVectorVMState};
use crate::vector_vm::{
    FDataSetIDTables, FDataSetMeta, FVMExternalFunction, FVMUserPtr, FVectorVMConstantTable,
};

/// System simulation scripts that use a shared execution context.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSystemSimulationScript {
    #[default]
    Spawn,
    Update,
    Num,
}

/// Data needed to process one event data set.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraEventHandlingInfo {
    pub spawn_counts: Vec<i32>,
    pub total_spawn_count: i32,
    pub source_emitter_guid: [u32; 4],
    pub source_emitter_name: String,
}

/// Binding of a VM execution to one Niagara data set.
#[derive(Clone, Copy, Debug, Default)]
pub struct FNiagaraDataSetExecutionInfo {
    pub data_set_index: Option<usize>,
    pub input_buffer_index: Option<usize>,
    pub start_instance: i32,
    pub b_update_instance_count: bool,
}

impl FNiagaraDataSetExecutionInfo {
    /// Initialize the execution binding.
    pub fn init(
        &mut self,
        data_set_index: usize,
        input_buffer_index: Option<usize>,
        start_instance: i32,
        b_update_instance_count: bool,
    ) {
        self.data_set_index = Some(data_set_index);
        self.input_buffer_index = input_buffer_index;
        self.start_instance = start_instance;
        self.b_update_instance_count = b_update_instance_count;
    }

    /// Clear the execution binding.
    pub fn reset(&mut self) {
        self.data_set_index = None;
        self.input_buffer_index = None;
        self.start_instance = 0;
        self.b_update_instance_count = false;
    }
}

/// Table of constant buffers supplied to a script execution.
#[derive(Clone, Debug, Default)]
pub struct FScriptExecutionConstantBufferTable {
    pub buffers: Vec<Vec<u32>>,
}

impl FScriptExecutionConstantBufferTable {
    /// Reset the table to a target capacity.
    pub fn reset(&mut self, reset_size: usize) {
        self.buffers.clear();
        self.buffers.reserve(reset_size);
    }

    /// Append one typed 32-bit buffer.
    pub fn add_typed_buffer(&mut self, buffer: &[u32]) {
        self.buffers.push(buffer.to_vec());
    }

    /// Append raw little-endian bytes as a 32-bit constant buffer.
    pub fn add_raw_buffer(&mut self, buffer: &[u8]) {
        let mut words = Vec::with_capacity(buffer.len().div_ceil(4));
        for chunk in buffer.chunks(4) {
            let mut bytes = [0u8; 4];
            bytes[..chunk.len()].copy_from_slice(chunk);
            words.push(u32::from_le_bytes(bytes));
        }
        self.buffers.push(words);
    }
}

/// Shared execution state for Niagara scripts that run on the CPU VectorVM.
pub struct FNiagaraScriptExecutionContextBase {
    pub vector_vm_state: Option<Box<FVectorVMState>>,
    pub function_table: Vec<FVMExternalFunction>,
    pub user_ptr_table: Vec<FVMUserPtr>,
    pub script_type: ENiagaraSystemSimulationScript,
}

impl Default for FNiagaraScriptExecutionContextBase {
    /// Create an empty Spawn execution context.
    fn default() -> Self {
        Self {
            vector_vm_state: None,
            function_table: Vec::new(),
            user_ptr_table: Vec::new(),
            script_type: ENiagaraSystemSimulationScript::Spawn,
        }
    }
}

impl FNiagaraScriptExecutionContextBase {
    /// Create an empty execution context for a script type.
    pub fn new(script_type: ENiagaraSystemSimulationScript) -> Self {
        Self {
            vector_vm_state: None,
            function_table: Vec::new(),
            user_ptr_table: Vec::new(),
            script_type,
        }
    }

    /// Allocate VM state from frozen script context data.
    pub fn init(&mut self, context_data: &[u8]) -> Result<(), String> {
        let state = runtime::alloc_vector_vm_state(context_data, EContextDataVerification::Verify)?;
        self.vector_vm_state = Some(state);
        Ok(())
    }

    /// Add one external function reached through the VM function table.
    pub fn add_external_function(&mut self, function: FVMExternalFunction) {
        self.function_table.push(function);
    }

    /// Add one shared user pointer table entry.
    pub fn add_user_ptr(&mut self, user_ptr: FVMUserPtr) {
        self.user_ptr_table.push(user_ptr);
    }

    /// Execute the VM over the supplied data sets and constants.
    pub fn execute(
        &mut self,
        data_sets: &mut [FNiagaraDataSet],
        num_instances: i32,
        constants: &FScriptExecutionConstantBufferTable,
    ) -> Result<(), String> {
        let mut state = self
            .vector_vm_state
            .take()
            .ok_or_else(|| "Niagara script context has no VectorVM state".to_string())?;
        let num_instances = num_instances.max(0);
        let register_len = num_instances as usize + 8;
        let mut vm_data_sets = Vec::with_capacity(data_sets.len());
        for data_set in data_sets.iter() {
            let compiled = data_set.get_compiled_data();
            let num_floats = compiled.total_float_components as usize;
            let num_ints = compiled.total_int32_components as usize;
            let num_halves = compiled.total_half_components as usize;
            let mut input_registers = Vec::with_capacity(num_floats + num_ints + num_halves);
            let mut output_registers = Vec::with_capacity(num_floats + num_ints + num_halves);
            if let Some(current) = data_set.get_current_data() {
                for component in &current.float_data {
                    let mut values = vec![0u32; register_len];
                    let count = component.len().min(register_len);
                    values[..count].copy_from_slice(&component[..count]);
                    input_registers.push(values);
                }
                for component in &current.int32_data {
                    let mut values = vec![0u32; register_len];
                    let count = component.len().min(register_len);
                    values[..count].copy_from_slice(&component[..count]);
                    input_registers.push(values);
                }
                for component in &current.half_data {
                    let mut values = vec![0u32; register_len];
                    let count = component.len().min(register_len);
                    values[..count].copy_from_slice(&component[..count]);
                    input_registers.push(values);
                }
            } else {
                for _ in 0..num_floats + num_ints + num_halves {
                    input_registers.push(vec![0u32; register_len]);
                }
            }
            if let Some(destination) = data_set.get_destination_data() {
                for component in &destination.float_data {
                    let mut values = vec![0u32; register_len];
                    let count = component.len().min(register_len);
                    values[..count].copy_from_slice(&component[..count]);
                    output_registers.push(values);
                }
                for component in &destination.int32_data {
                    let mut values = vec![0u32; register_len];
                    let count = component.len().min(register_len);
                    values[..count].copy_from_slice(&component[..count]);
                    output_registers.push(values);
                }
                for component in &destination.half_data {
                    let mut values = vec![0u32; register_len];
                    let count = component.len().min(register_len);
                    values[..count].copy_from_slice(&component[..count]);
                    output_registers.push(values);
                }
            } else {
                for _ in 0..num_floats + num_ints + num_halves {
                    output_registers.push(vec![0u32; register_len]);
                }
            }
            let id_tables = if data_set.requires_persistent_ids() {
                let id_table = data_set
                    .get_destination_data()
                    .map(|buffer| buffer.id_to_index_table.clone())
                    .unwrap_or_default();
                Some(FDataSetIDTables {
                    id_table,
                    free_id_table: data_set.free_ids_table.clone(),
                    spawned_ids_table: data_set.spawned_ids_table.clone(),
                    num_free_ids: data_set.num_free_ids,
                    num_spawned_ids: data_set.num_spawned_ids,
                    max_used_id: data_set.max_used_id,
                    id_acquire_tag: data_set.id_acquire_tag,
                })
            } else {
                None
            };
            vm_data_sets.push(FDataSetMeta {
                input_registers,
                output_registers,
                input_register_type_offsets: [0, num_floats as u32, (num_floats + num_ints) as u32],
                output_register_type_offsets: [
                    0,
                    num_floats as u32,
                    (num_floats + num_ints) as u32,
                ],
                data_set_access_index: -1,
                instance_offset: 0,
                id_tables,
            });
        }
        let constant_tables: Vec<FVectorVMConstantTable> = constants
            .buffers
            .iter()
            .cloned()
            .map(|data| FVectorVMConstantTable { data })
            .collect();
        {
            let mut exec_ctx = FVectorVMExecContext {
                internal: FVectorVMExecInternal::default(),
                vvm_state: &mut state,
                data_sets: &mut vm_data_sets,
                ext_function_table: &self.function_table,
                user_ptr_table: &self.user_ptr_table,
                num_instances,
                constant_tables: &constant_tables,
            };
            runtime::exec_vector_vm_state(&mut exec_ctx);
        }
        for (data_set_index, data_set) in data_sets.iter_mut().enumerate() {
            let Some(meta) = vm_data_sets.get(data_set_index) else {
                continue;
            };
            let output_count = state
                .num_output_per_data_set
                .get(data_set_index)
                .copied()
                .unwrap_or(0)
                .max(0) as usize;
            if let Some(destination) = data_set.get_destination_data_mut() {
                let num_floats = meta.output_register_type_offsets[1] as usize;
                let num_ints = meta.output_register_type_offsets[2] as usize - num_floats;
                let float_count = num_floats.min(destination.float_data.len());
                for (component_index, component) in destination
                    .float_data
                    .iter_mut()
                    .enumerate()
                    .take(float_count)
                {
                    if let Some(source) = meta.output_registers.get(component_index) {
                        copy_output_component(source, component, output_count);
                    }
                }
                let int_count = num_ints.min(destination.int32_data.len());
                for (component_index, component) in destination
                    .int32_data
                    .iter_mut()
                    .enumerate()
                    .take(int_count)
                {
                    if let Some(source) = meta.output_registers.get(num_floats + component_index) {
                        copy_output_component(source, component, output_count);
                    }
                }
                let half_start = num_floats + num_ints;
                for (component_index, component) in destination.half_data.iter_mut().enumerate() {
                    if let Some(source) = meta.output_registers.get(half_start + component_index) {
                        copy_output_component(source, component, output_count);
                    }
                }
                destination.set_num_instances(output_count as u32);
                if let Some(ids) = &meta.id_tables {
                    destination.id_to_index_table = ids.id_table.clone();
                    destination.id_acquire_tag = ids.id_acquire_tag;
                }
            }
            if let Some(ids) = &meta.id_tables {
                data_set.free_ids_table = ids.free_id_table.clone();
                data_set.spawned_ids_table = ids.spawned_ids_table.clone();
                data_set.num_free_ids = ids.num_free_ids;
                data_set.num_spawned_ids = ids.num_spawned_ids;
                data_set.max_used_id = ids.max_used_id;
                data_set.id_acquire_tag = ids.id_acquire_tag;
            }
        }
        self.vector_vm_state = Some(state);
        Ok(())
    }
}

/// Copy VM output values back into one destination component buffer.
fn copy_output_component(source: &[u32], destination: &mut [u32], count: usize) {
    let count = count.min(source.len()).min(destination.len());
    destination[..count].copy_from_slice(&source[..count]);
}

/// Legacy-compatible owner of one Niagara script VM context.
pub struct FNiagaraScriptExecutionContext {
    pub base: FNiagaraScriptExecutionContextBase,
    pub script_type: ENiagaraSystemSimulationScript,
}

impl FNiagaraScriptExecutionContext {
    /// Create an empty script execution context.
    pub fn new(script_type: ENiagaraSystemSimulationScript) -> Self {
        Self {
            base: FNiagaraScriptExecutionContextBase::new(script_type),
            script_type,
        }
    }

    /// Initialize the VM from frozen script context data.
    pub fn init(&mut self, context_data: &[u8]) -> Result<(), String> {
        self.base.init(context_data)
    }

    /// Execute the script over the supplied data sets.
    pub fn execute(
        &mut self,
        data_sets: &mut [FNiagaraDataSet],
        num_instances: i32,
        constants: &FScriptExecutionConstantBufferTable,
    ) -> Result<(), String> {
        self.base.execute(data_sets, num_instances, constants)
    }
}
