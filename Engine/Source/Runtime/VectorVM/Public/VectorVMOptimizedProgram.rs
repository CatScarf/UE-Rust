/// A VectorVM program already lowered to the optimized bytecode encoding.
#[derive(Clone, Debug, Default)]
pub struct FVectorVMOptimizedProgram {
    pub bytecode: Vec<u8>,
    pub const_remap: Vec<u16>,
    pub input_remap_table: Vec<u16>,
    pub input_data_set_offsets: Vec<u16>,
    pub output_remap_data_set_idx: Vec<u8>,
    pub output_remap_data_type: Vec<u16>,
    pub output_remap_dst: Vec<u16>,
    pub ext_fn_num_inputs: Vec<i32>,
    pub ext_fn_num_outputs: Vec<i32>,
    pub max_output_data_set: u32,
    pub num_consts_alloced: u16,
    pub num_temp_registers: u32,
    pub num_no_advance_inputs: u16,
    pub num_output_instructions: u16,
    pub max_ext_fn_registers: u32,
    pub num_dummy_regs_req: u32,
    pub max_ext_fn_used: i32,
    pub flags: u32,
}

impl FVectorVMOptimizedProgram {
    /// Whether the program has no bytecode.
    pub fn is_empty(&self) -> bool {
        self.bytecode.is_empty()
    }
}
