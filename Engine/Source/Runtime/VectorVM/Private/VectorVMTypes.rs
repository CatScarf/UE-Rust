use super::optimized_program::FVectorVMOptimizedProgram;
use super::{FDataSetMeta, FVMExternalFunction, FVMUserPtr, FVectorVMConstantTable};

/// One four-lane VM register interpreted as raw 32-bit words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FVecReg {
    pub words: [u32; 4],
}

impl FVecReg {
    /// Broadcasting a 32-bit word across all four lanes.
    pub fn splat(word: u32) -> Self {
        Self { words: [word; 4] }
    }
}

/// Metadata and resolved callback for one external VM function.
#[derive(Clone, Default)]
pub struct FVectorVMExtFunctionData {
    pub function: Option<FVMExternalFunction>,
    pub num_inputs: i32,
    pub num_outputs: i32,
}

/// Cached execution sizing computed for the last instance count.
#[derive(Clone, Copy, Debug, Default)]
pub struct FVectorVMExecCache {
    pub num_bytes_required_per_batch: u32,
    pub per_batch_register_data_bytes_required: u32,
    pub max_chunks_per_batch: u32,
    pub max_instances_per_chunk: u32,
}

/// Executable VectorVM state allocated from frozen context data.
#[derive(Default)]
pub struct FVectorVMState {
    pub bytecode: Vec<u8>,
    pub constant_buffers: Vec<FVecReg>,
    pub ext_function_table: Vec<FVectorVMExtFunctionData>,
    pub num_output_per_data_set: Vec<i32>,
    pub const_remap_table: Vec<u16>,
    pub input_remap_table: Vec<u16>,
    pub input_data_set_offsets: Vec<u16>,
    pub output_remap_data_set_idx: Vec<u8>,
    pub output_remap_data_type: Vec<u16>,
    pub output_remap_dst: Vec<u16>,
    pub const_map_cache_idx: Vec<u8>,
    pub const_map_cache_src: Vec<u16>,
    pub input_map_cache_idx: Vec<u8>,
    pub input_map_cache_src: Vec<u16>,
    pub num_instances_exec_cached: i32,
    pub flags: u32,
    pub num_ext_functions: u32,
    pub max_ext_fn_registers: u32,
    pub num_temp_registers: u32,
    pub num_const_buffers: u32,
    pub num_input_buffers: u32,
    pub num_input_data_sets: u32,
    pub num_outputs_remapped: u32,
    pub num_output_buffers: u32,
    pub max_output_data_set: u32,
    pub num_dummy_regs_required: u32,
    pub batch_overhead_size: u32,
    pub chunk_local_data_output_idx_num_bytes: u32,
    pub chunk_local_num_output_num_bytes: u32,
    pub chunk_local_output_mask_idx_num_bytes: u32,
    pub optimizer_hash_id: u64,
    pub total_num_bytes: u32,
    pub exec_ctx_cache: FVectorVMExecCache,
    pub frozen_program: Option<FVectorVMOptimizedProgram>,
}

/// Owned form of the runtime tables thawed from context data.
#[derive(Default)]
pub struct FVectorVMRuntimeContext {
    pub output_bytecode: Vec<u8>,
    pub const_remap: Vec<u16>,
    pub input_remap_table: Vec<u16>,
    pub input_data_set_offsets: Vec<u16>,
    pub output_remap_data_set_idx: Vec<u8>,
    pub output_remap_data_type: Vec<u16>,
    pub output_remap_dst: Vec<u16>,
    pub ext_fn_table: Vec<FVectorVMExtFunctionData>,
    pub num_bytecode_bytes: u32,
    pub max_output_data_set: u32,
    pub num_consts_alloced: u16,
    pub num_temp_registers: u32,
    pub num_consts_remapped: u16,
    pub num_inputs_remapped: u16,
    pub num_no_advance_inputs: u16,
    pub num_input_data_sets: u16,
    pub num_outputs_remapped: u16,
    pub num_output_instructions: u16,
    pub num_ext_fns: u32,
    pub max_ext_fn_registers: u32,
    pub num_dummy_regs_req: u32,
    pub max_ext_fn_used: i32,
    pub flags: u32,
    pub optimize_hash_id: u64,
}

/// Dimensions of one VM execution batch and chunk.
#[derive(Clone, Copy, Debug, Default)]
pub struct FVectorVMExecInternal {
    pub num_bytes_required_per_batch: u32,
    pub per_batch_register_data_bytes_required: u32,
    pub max_chunks_per_batch: u32,
    pub max_instances_per_chunk: u32,
}

/// All state needed to run one VectorVM state over a set of data sets.
pub struct FVectorVMExecContext<'a> {
    pub internal: FVectorVMExecInternal,
    pub vvm_state: &'a mut FVectorVMState,
    pub data_sets: &'a mut [FDataSetMeta],
    pub ext_function_table: &'a [FVMExternalFunction],
    pub user_ptr_table: &'a [FVMUserPtr],
    pub num_instances: i32,
    pub constant_tables: &'a [FVectorVMConstantTable],
}

impl FVectorVMExecContext<'_> {
    /// Borrow the mutable VM state.
    pub fn state(&self) -> &FVectorVMState {
        self.vvm_state
    }

    /// Borrow the mutable VM state.
    pub fn state_mut(&mut self) -> &mut FVectorVMState {
        self.vvm_state
    }
}
