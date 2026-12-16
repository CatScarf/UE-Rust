use super::types::{FVectorVMExtFunctionData, FVectorVMRuntimeContext};
use super::{
    EVectorVMOp, EVectorVMOpCategory, VVM_FLAG_HAS_RAND_INSTRUCTION,
    VVM_FLAG_OPT_SAVE_INTERMEDIATE_STATE,
};
use super::{get_op_name, op_category, op_from_u8, op_num_inputs};

/// Optimizer version identifier matching UE 6 cache invalidation semantics.
pub const OPTIMIZER_VERSION: &str = "427AED23-D65F-4186-B0C2-E768A93DAADD";

/// Register table type tag: temporary register.
pub const VVM_RT_TEMPREG: u8 = 0;
/// Register table type tag: constant buffer slot.
pub const VVM_RT_CONST: u8 = 1;
/// Register table type tag: dataset input slot.
pub const VVM_RT_INPUT: u8 = 2;
/// Register table type tag: dataset output slot.
pub const VVM_RT_OUTPUT: u8 = 3;
/// Register table type tag: unused or invalid operand.
pub const VVM_RT_INVALID: u8 = 4;

/// Optimizer error flag: allocation failure.
pub const VVM_OPT_ERR_OUT_OF_MEMORY: u32 = 1 << 0;
/// Optimizer error flag: 16-bit index overflow.
pub const VVM_OPT_ERR_OVERFLOW: u32 = 1 << 1;
/// Optimizer error flag: malformed input bytecode.
pub const VVM_OPT_ERR_BYTECODE: u32 = 1 << 2;
/// Optimizer error flag: invalid register usage table.
pub const VVM_OPT_ERR_REGISTER_USAGE: u32 = 1 << 3;
/// Optimizer error flag: invalid constant remap table.
pub const VVM_OPT_ERR_CONST_REMAP: u32 = 1 << 4;
/// Optimizer error flag: invalid instruction buffer.
pub const VVM_OPT_ERR_INSTRUCTIONS: u32 = 1 << 5;
/// Optimizer error flag: invalid SSA buffer.
pub const VVM_OPT_ERR_INPUT_MERGE_BUFFER: u32 = 1 << 6;
/// Optimizer error flag: instruction reorder error.
pub const VVM_OPT_ERR_INSTRUCTION_REORDER: u32 = 1 << 7;
/// Optimizer error flag: SSA remap failure.
pub const VVM_OPT_ERR_SSA_REMAP: u32 = 1 << 8;
/// Optimizer error flag: optimized bytecode write failure.
pub const VVM_OPT_ERR_OPTIMIZED_BYTECODE: u32 = 1 << 9;
/// Optimizer error flag: invalid external function reference.
pub const VVM_OPT_ERR_EXTERNAL_FUNCTION: u32 = 1 << 10;
/// Optimizer error flag: dead code elimination exceeded limit.
pub const VVM_OPT_ERR_REDUNDANT_INSTRUCTION: u32 = 1 << 11;
/// Optimizer error flag: fatal unrecoverable failure.
pub const VVM_OPT_ERR_FATAL: u32 = 1 << 31;

/// Intermediate representation of a single VectorVM instruction during optimization.
#[derive(Clone, Debug)]
pub struct FVectorVMOptimizeInstruction {
    pub op_code: EVectorVMOp,
    pub op_cat: EVectorVMOpCategory,
    pub ptr_offset_in_orig_bytecode: u32,
    pub ptr_offset_in_optimized_bytecode: u32,
    pub index: i32,
    pub ins_merged_idx: i32,
    pub output_merge_idx: [i32; 2],
    pub reg_ptr_offset: u16,
    pub num_input_registers: i32,
    pub num_output_registers: i32,
    pub data_set_idx: u16,
    pub input_idx: u16,
    pub dst_reg_idx: u16,
    pub output_merge_idx_single: i32,
    pub serial_idx: u16,
    pub ext_fn_idx: u16,
    pub ext_fn_num_inputs: u16,
    pub ext_fn_num_outputs: u16,
    pub stat_id: u16,
}

impl Default for FVectorVMOptimizeInstruction {
    /// Create a default unmerged intermediate instruction.
    fn default() -> Self {
        Self {
            op_code: EVectorVMOp::done,
            op_cat: EVectorVMOpCategory::Other,
            ptr_offset_in_orig_bytecode: 0,
            ptr_offset_in_optimized_bytecode: 0,
            index: 0,
            ins_merged_idx: -1,
            output_merge_idx: [-1, -1],
            reg_ptr_offset: 0,
            num_input_registers: 0,
            num_output_registers: 0,
            data_set_idx: 0,
            input_idx: 0,
            dst_reg_idx: 0,
            output_merge_idx_single: -1,
            serial_idx: 0,
            ext_fn_idx: 0,
            ext_fn_num_inputs: 0,
            ext_fn_num_outputs: 0,
            stat_id: 0,
        }
    }
}

/// Optional script identification passed by the caller.
#[derive(Clone, Debug, Default)]
pub struct FVectorVMOptimizerInit {
    pub script_name: String,
}

/// Error state recorded by the VectorVM optimizer.
#[derive(Clone, Copy, Debug, Default)]
pub struct FVectorVMOptimizerError {
    pub flags: u32,
    pub line: u32,
}

/// Intermediate IR and register tables retained when requested by optimizer flags.
#[derive(Clone, Debug, Default)]
pub struct FVectorVMOptimizerIntermediate {
    pub instructions: Vec<FVectorVMOptimizeInstruction>,
    pub register_usage_type: Vec<u8>,
    pub register_usage_buffer: Vec<u16>,
    pub ssa_register_usage_buffer: Vec<u16>,
    pub parent_instruction_idx: Vec<u16>,
    pub num_registers_used: u32,
}

/// Optimizer state holding both the runtime context output and intermediate IR.
#[derive(Default)]
pub struct FVectorVMOptimizerContext {
    pub runtime: FVectorVMRuntimeContext,
    pub const_remap_to_remapped: Vec<u16>,
    pub init: FVectorVMOptimizerInit,
    pub error: FVectorVMOptimizerError,
    pub intermediate: FVectorVMOptimizerIntermediate,
}

/// Pair of merge-candidate instructions produced by Step 13.
#[derive(Clone, Copy, Debug)]
struct FMergableOp {
    ins_idx0: usize,
    ins_idx1: usize,
    merge_type: i32,
}

/// Allocate a fresh optimizer context.
pub fn alloc_optimizer_context() -> FVectorVMOptimizerContext {
    FVectorVMOptimizerContext::default()
}

/// Clear all optimizer outputs and intermediate buffers while preserving init and error state.
pub fn free_optimizer_context(opt_context: &mut FVectorVMOptimizerContext) {
    let init = std::mem::take(&mut opt_context.init);
    let error = opt_context.error;
    let hash_id = opt_context.runtime.optimize_hash_id;
    *opt_context = FVectorVMOptimizerContext::default();
    opt_context.init = init;
    opt_context.error = error;
    opt_context.runtime.optimize_hash_id = hash_id;
}

/// Record an optimizer error flag and free context on fatal errors.
fn set_optimizer_error(opt_context: &mut FVectorVMOptimizerContext, flags: u32, line: u32) -> u32 {
    opt_context.error.line = line;
    opt_context.error.flags |= flags;
    if opt_context.error.flags & VVM_OPT_ERR_FATAL != 0 {
        free_optimizer_context(opt_context);
    }
    opt_context.error.flags
}

/// Read an unaligned little-endian u16 from bytecode.
fn read_u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

/// Remap an original byte-offset constant operand to a dense 32-bit constant index.
fn remap_const(
    opt_context: &mut FVectorVMOptimizerContext,
    const_byte_offset: u16,
) -> Result<u16, u32> {
    if const_byte_offset & 3 != 0 {
        return Err(VVM_OPT_ERR_CONST_REMAP | VVM_OPT_ERR_FATAL);
    }
    let const_idx = usize::from(const_byte_offset >> 2);
    if const_idx >= usize::from(opt_context.runtime.num_consts_alloced) {
        let new_alloc = ((const_idx + 1 + 511) & !511).min(0x1_0000);
        if const_idx >= new_alloc {
            return Err(VVM_OPT_ERR_OVERFLOW | VVM_OPT_ERR_CONST_REMAP | VVM_OPT_ERR_FATAL);
        }
        opt_context
            .const_remap_to_remapped
            .resize(new_alloc, 0xFFFF);
        opt_context.runtime.const_remap.resize(new_alloc, 0xFFFF);
        opt_context.runtime.num_consts_alloced = new_alloc as u16;
    }
    if opt_context.const_remap_to_remapped[const_idx] == 0xFFFF {
        let remapped = opt_context.runtime.num_consts_remapped;
        opt_context.const_remap_to_remapped[const_idx] = remapped;
        opt_context.runtime.const_remap[usize::from(remapped)] = const_idx as u16;
        opt_context.runtime.num_consts_remapped += 1;
    }
    Ok(opt_context.const_remap_to_remapped[const_idx])
}

/// Append one register usage entry and update instruction input or output count.
fn push_reg_usage(
    opt_context: &mut FVectorVMOptimizerContext,
    ins_idx: usize,
    reg_idx: u16,
    reg_type: u8,
    is_output: bool,
) -> Result<(), u32> {
    let value = if reg_type == VVM_RT_CONST {
        remap_const(opt_context, reg_idx)?
    } else {
        reg_idx
    };
    opt_context.intermediate.register_usage_buffer.push(value);
    opt_context.intermediate.register_usage_type.push(reg_type);
    let ins = &mut opt_context.intermediate.instructions[ins_idx];
    if is_output {
        ins.num_output_registers += 1;
    } else {
        ins.num_input_registers += 1;
    }
    opt_context.intermediate.num_registers_used += 1;
    Ok(())
}

/// Push a new intermediate instruction and return its index.
fn push_new_instruction(
    opt_context: &mut FVectorVMOptimizerContext,
    op_code: EVectorVMOp,
    orig_offset: u32,
) -> usize {
    let idx = opt_context.intermediate.instructions.len();
    let reg_ptr_offset = opt_context.intermediate.num_registers_used as u16;
    opt_context
        .intermediate
        .instructions
        .push(FVectorVMOptimizeInstruction {
            op_code,
            op_cat: op_category(op_code),
            ptr_offset_in_orig_bytecode: orig_offset,
            index: idx as i32,
            reg_ptr_offset,
            ..FVectorVMOptimizeInstruction::default()
        });
    idx
}

/// Step 1: Parse original compiler bytecode into intermediate instructions and register usage.
fn parse_instructions(
    opt_context: &mut FVectorVMOptimizerContext,
    bytecode: &[u8],
    ext_fn_io_data: &[FVectorVMExtFunctionData],
) -> Result<(), u32> {
    let mut pos = 0usize;
    let mut num_output_instructions = 0u16;
    while pos < bytecode.len() {
        let orig_offset = pos as u32;
        let op_byte = bytecode[pos];
        let op_code = op_from_u8(op_byte).ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
        let ins_idx = push_new_instruction(opt_context, op_code, orig_offset);
        pos += 1;
        match op_code {
            EVectorVMOp::done => {}
            EVectorVMOp::inputdata_float
            | EVectorVMOp::inputdata_int32
            | EVectorVMOp::inputdata_half
            | EVectorVMOp::inputdata_noadvance_float
            | EVectorVMOp::inputdata_noadvance_int32
            | EVectorVMOp::inputdata_noadvance_half => {
                let data_set_idx =
                    read_u16_le(bytecode, pos).ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let input_reg_idx = read_u16_le(bytecode, pos + 2)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let dst_reg_idx = read_u16_le(bytecode, pos + 4)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let ins = &mut opt_context.intermediate.instructions[ins_idx];
                ins.data_set_idx = data_set_idx;
                ins.input_idx = input_reg_idx;
                push_reg_usage(opt_context, ins_idx, dst_reg_idx, VVM_RT_TEMPREG, true)?;
                if matches!(
                    op_code,
                    EVectorVMOp::inputdata_noadvance_float
                        | EVectorVMOp::inputdata_noadvance_int32
                        | EVectorVMOp::inputdata_noadvance_half
                ) {
                    opt_context.runtime.num_no_advance_inputs += 1;
                }
                pos += 6;
            }
            EVectorVMOp::outputdata_float
            | EVectorVMOp::outputdata_int32
            | EVectorVMOp::outputdata_half => {
                let op_type = *bytecode
                    .get(pos)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?
                    & 1;
                let data_set_idx = read_u16_le(bytecode, pos + 1)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let dst_idx_reg = read_u16_le(bytecode, pos + 3)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let src_reg = read_u16_le(bytecode, pos + 5)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let dst_reg_idx = read_u16_le(bytecode, pos + 7)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                if data_set_idx >= 0xFF {
                    return Err(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL);
                }
                opt_context.runtime.max_output_data_set = opt_context
                    .runtime
                    .max_output_data_set
                    .max(u32::from(data_set_idx) + 1);
                let ins = &mut opt_context.intermediate.instructions[ins_idx];
                ins.data_set_idx = data_set_idx;
                ins.dst_reg_idx = dst_reg_idx;
                ins.serial_idx = num_output_instructions;
                num_output_instructions += 1;
                push_reg_usage(opt_context, ins_idx, dst_idx_reg, VVM_RT_TEMPREG, false)?;
                let src_type = if op_type == 0 {
                    VVM_RT_TEMPREG
                } else {
                    VVM_RT_CONST
                };
                push_reg_usage(opt_context, ins_idx, src_reg, src_type, false)?;
                pos += 9;
            }
            EVectorVMOp::acquireindex => {
                let op_type = *bytecode
                    .get(pos)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?
                    & 1;
                let data_set_idx = read_u16_le(bytecode, pos + 1)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let input_reg_idx = read_u16_le(bytecode, pos + 3)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let output_reg = read_u16_le(bytecode, pos + 5)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                if data_set_idx >= 0xFF {
                    return Err(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL);
                }
                opt_context.runtime.max_output_data_set = opt_context
                    .runtime
                    .max_output_data_set
                    .max(u32::from(data_set_idx) + 1);
                opt_context.intermediate.instructions[ins_idx].data_set_idx = data_set_idx;
                let in_type = if op_type == 0 {
                    VVM_RT_TEMPREG
                } else {
                    VVM_RT_CONST
                };
                push_reg_usage(opt_context, ins_idx, input_reg_idx, in_type, false)?;
                push_reg_usage(opt_context, ins_idx, output_reg, VVM_RT_TEMPREG, true)?;
                pos += 7;
            }
            EVectorVMOp::external_func_call => {
                let ext_fn_idx =
                    read_u16_le(bytecode, pos).ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let ext_fn = ext_fn_io_data
                    .get(usize::from(ext_fn_idx))
                    .ok_or(VVM_OPT_ERR_EXTERNAL_FUNCTION | VVM_OPT_ERR_FATAL)?;
                let operand_base = pos + 2;
                let total_operands = (ext_fn.num_inputs + ext_fn.num_outputs) as usize;
                {
                    let ins = &mut opt_context.intermediate.instructions[ins_idx];
                    ins.ext_fn_idx = ext_fn_idx;
                    ins.ext_fn_num_inputs = ext_fn.num_inputs as u16;
                    ins.ext_fn_num_outputs = ext_fn.num_outputs as u16;
                }
                for i in 0..ext_fn.num_inputs as usize {
                    let val = read_u16_le(bytecode, operand_base + i * 2)
                        .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                    if val == 0xFFFF {
                        push_reg_usage(opt_context, ins_idx, 0xFFFF, VVM_RT_INVALID, false)?;
                    } else if val & 0x8000 != 0 {
                        push_reg_usage(opt_context, ins_idx, val & 0x7FFF, VVM_RT_TEMPREG, false)?;
                    } else {
                        push_reg_usage(opt_context, ins_idx, val, VVM_RT_CONST, false)?;
                    }
                }
                for i in 0..ext_fn.num_outputs as usize {
                    let idx = ext_fn.num_inputs as usize + i;
                    let val = read_u16_le(bytecode, operand_base + idx * 2)
                        .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                    push_reg_usage(opt_context, ins_idx, val, VVM_RT_TEMPREG, true)?;
                }
                opt_context.runtime.max_ext_fn_used = opt_context
                    .runtime
                    .max_ext_fn_used
                    .max(i32::from(ext_fn_idx));
                opt_context.runtime.max_ext_fn_registers = opt_context
                    .runtime
                    .max_ext_fn_registers
                    .max(total_operands as u32);
                pos = operand_base + total_operands * 2;
            }
            EVectorVMOp::exec_index => {
                let dst =
                    read_u16_le(bytecode, pos).ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                push_reg_usage(opt_context, ins_idx, dst, VVM_RT_TEMPREG, true)?;
                pos += 2;
            }
            EVectorVMOp::enter_stat_scope => {
                let stat_id = *bytecode
                    .get(pos)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                opt_context.intermediate.instructions[ins_idx].stat_id = u16::from(stat_id);
                pos += 2;
            }
            EVectorVMOp::exit_stat_scope => {}
            EVectorVMOp::update_id | EVectorVMOp::acquire_id => {
                let data_set_idx =
                    read_u16_le(bytecode, pos).ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let id_idx_reg = read_u16_le(bytecode, pos + 2)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let id_tag_reg = read_u16_le(bytecode, pos + 4)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                opt_context.intermediate.instructions[ins_idx].data_set_idx = data_set_idx;
                let is_output = op_code == EVectorVMOp::acquire_id;
                push_reg_usage(opt_context, ins_idx, id_idx_reg, VVM_RT_TEMPREG, is_output)?;
                push_reg_usage(opt_context, ins_idx, id_tag_reg, VVM_RT_TEMPREG, is_output)?;
                pos += 6;
            }
            _ => {
                if op_category(op_code) != EVectorVMOpCategory::Op {
                    return Err(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL);
                }
                let num_in = op_num_inputs(op_code);
                let num_out = 1i32;
                let const_flags = *bytecode
                    .get(pos)
                    .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                let total = (num_in + num_out) as usize;
                let operand_base = pos + 1;
                let mut regs = [0u16; 4];
                let mut types = [VVM_RT_TEMPREG; 4];
                for (slot, reg) in regs.iter_mut().enumerate().take(total) {
                    *reg = read_u16_le(bytecode, operand_base + slot * 2)
                        .ok_or(VVM_OPT_ERR_BYTECODE | VVM_OPT_ERR_FATAL)?;
                }
                for slot in 0..(num_in as usize).min(3) {
                    if const_flags & (1u8 << slot) != 0 {
                        regs[slot] = remap_const(opt_context, regs[slot])?;
                        types[slot] = VVM_RT_CONST;
                    }
                }
                opt_context
                    .intermediate
                    .register_usage_buffer
                    .extend_from_slice(&regs[..total]);
                opt_context
                    .intermediate
                    .register_usage_type
                    .extend_from_slice(&types[..total]);
                let ins = &mut opt_context.intermediate.instructions[ins_idx];
                ins.num_input_registers = num_in;
                ins.num_output_registers = num_out;
                opt_context.intermediate.num_registers_used += total as u32;
                pos = operand_base + total * 2;
            }
        }
    }
    Ok(())
}

/// Step 2 and Step 3: Populate external function table and verify table invariants.
fn setup_ext_fns_and_verify(
    opt_context: &mut FVectorVMOptimizerContext,
    ext_fn_io_data: &[FVectorVMExtFunctionData],
) -> Result<(), u32> {
    if !ext_fn_io_data.is_empty() {
        opt_context.runtime.ext_fn_table = ext_fn_io_data
            .iter()
            .map(|entry| FVectorVMExtFunctionData {
                function: None,
                num_inputs: entry.num_inputs,
                num_outputs: entry.num_outputs,
            })
            .collect();
        opt_context.runtime.num_ext_fns = ext_fn_io_data.len() as u32;
    } else {
        opt_context.runtime.ext_fn_table.clear();
        opt_context.runtime.num_ext_fns = 0;
        opt_context.runtime.max_ext_fn_registers = 0;
    }
    if opt_context.runtime.num_consts_remapped > opt_context.runtime.num_consts_alloced {
        return Err(VVM_OPT_ERR_OUT_OF_MEMORY | VVM_OPT_ERR_CONST_REMAP | VVM_OPT_ERR_FATAL);
    }
    let remapped_count = usize::from(opt_context.runtime.num_consts_remapped);
    if remapped_count < usize::from(opt_context.runtime.num_consts_alloced)
        && opt_context.runtime.const_remap[remapped_count] != 0xFFFF
    {
        return Err(VVM_OPT_ERR_OUT_OF_MEMORY | VVM_OPT_ERR_CONST_REMAP | VVM_OPT_ERR_FATAL);
    }
    for i in 0..remapped_count {
        let orig = opt_context.runtime.const_remap[i];
        if orig >= opt_context.runtime.num_consts_alloced {
            return Err(VVM_OPT_ERR_OUT_OF_MEMORY | VVM_OPT_ERR_CONST_REMAP | VVM_OPT_ERR_FATAL);
        }
        if opt_context.const_remap_to_remapped[usize::from(orig)] != i as u16 {
            return Err(VVM_OPT_ERR_OUT_OF_MEMORY | VVM_OPT_ERR_CONST_REMAP | VVM_OPT_ERR_FATAL);
        }
    }
    if opt_context.intermediate.num_registers_used >= 0xFFFF {
        return Err(VVM_OPT_ERR_OUT_OF_MEMORY | VVM_OPT_ERR_REGISTER_USAGE | VVM_OPT_ERR_FATAL);
    }
    Ok(())
}

/// Step 5: Rename temporary registers into SSA slots across the current instruction stream.
fn compute_ssa_registers(opt_context: &mut FVectorVMOptimizerContext) -> Result<u16, u32> {
    opt_context.intermediate.ssa_register_usage_buffer =
        opt_context.intermediate.register_usage_buffer.clone();
    let mut ssa_reg_count = 0u16;
    let num_ins = opt_context.intermediate.instructions.len();
    for out_ins_idx in 0..num_ins {
        let out_reg_ptr =
            usize::from(opt_context.intermediate.instructions[out_ins_idx].reg_ptr_offset);
        let out_num_in =
            opt_context.intermediate.instructions[out_ins_idx].num_input_registers as usize;
        let out_num_out =
            opt_context.intermediate.instructions[out_ins_idx].num_output_registers as usize;
        let out_op_code = opt_context.intermediate.instructions[out_ins_idx].op_code;
        for j in 0..out_num_out {
            let reg_idx = out_reg_ptr + out_num_in + j;
            let out_reg = opt_context.intermediate.register_usage_buffer[reg_idx];
            let reg_type = opt_context.intermediate.register_usage_type[reg_idx];
            if out_reg == 0xFFFF || reg_type != VVM_RT_TEMPREG {
                opt_context.intermediate.ssa_register_usage_buffer[reg_idx] = 0xFFFF;
                continue;
            }
            opt_context.intermediate.ssa_register_usage_buffer[reg_idx] = ssa_reg_count;
            let mut last_used_as_input = false;
            let mut overwritten = false;
            for in_ins_idx in (out_ins_idx + 1)..num_ins {
                let in_reg_ptr =
                    usize::from(opt_context.intermediate.instructions[in_ins_idx].reg_ptr_offset);
                let in_num_in =
                    opt_context.intermediate.instructions[in_ins_idx].num_input_registers as usize;
                let in_num_out =
                    opt_context.intermediate.instructions[in_ins_idx].num_output_registers as usize;
                let in_op_cat = opt_context.intermediate.instructions[in_ins_idx].op_cat;
                for ii in 0..in_num_in {
                    if opt_context.intermediate.register_usage_buffer[in_reg_ptr + ii] == out_reg {
                        if in_op_cat == EVectorVMOpCategory::Output {
                            if out_op_code == EVectorVMOp::acquireindex {
                                if j == ii {
                                    opt_context.intermediate.ssa_register_usage_buffer
                                        [in_reg_ptr + j] = ssa_reg_count;
                                    last_used_as_input = true;
                                }
                            } else {
                                opt_context.intermediate.ssa_register_usage_buffer
                                    [in_reg_ptr + 1] = ssa_reg_count;
                                last_used_as_input = true;
                            }
                        } else {
                            last_used_as_input = true;
                            opt_context.intermediate.ssa_register_usage_buffer[in_reg_ptr + ii] =
                                ssa_reg_count;
                        }
                    }
                }
                for ii in 0..in_num_out {
                    if opt_context.intermediate.register_usage_buffer[in_reg_ptr + in_num_in + ii]
                        == out_reg
                    {
                        ssa_reg_count = ssa_reg_count
                            .checked_add(1)
                            .ok_or(VVM_OPT_ERR_SSA_REMAP | VVM_OPT_ERR_OVERFLOW)?;
                        overwritten = true;
                        break;
                    }
                }
                if overwritten {
                    break;
                }
            }
            if !overwritten {
                if last_used_as_input || out_op_code == EVectorVMOp::acquire_id {
                    ssa_reg_count = ssa_reg_count
                        .checked_add(1)
                        .ok_or(VVM_OPT_ERR_SSA_REMAP | VVM_OPT_ERR_OVERFLOW)?;
                } else {
                    opt_context.intermediate.ssa_register_usage_buffer[reg_idx] = 0xFFFF;
                }
            }
        }
    }
    if ssa_reg_count == 0xFFFF {
        return Err(VVM_OPT_ERR_SSA_REMAP | VVM_OPT_ERR_OVERFLOW);
    }
    Ok(ssa_reg_count)
}

/// Return whether any subsequent instruction reads the given temp SSA register.
fn is_ssa_reg_used_after(
    opt_context: &FVectorVMOptimizerContext,
    start_idx: usize,
    reg_idx: u16,
) -> bool {
    let instructions = &opt_context.intermediate.instructions;
    for ins in &instructions[start_idx..] {
        let base = usize::from(ins.reg_ptr_offset);
        for k in 0..ins.num_input_registers as usize {
            if opt_context.intermediate.register_usage_type[base + k] == VVM_RT_TEMPREG
                && opt_context.intermediate.ssa_register_usage_buffer[base + k] == reg_idx
            {
                return true;
            }
        }
    }
    false
}

/// Step 6: Iteratively remove Op-category instructions whose outputs are never read.
fn remove_dead_instructions(opt_context: &mut FVectorVMOptimizerContext) -> Result<usize, u32> {
    let mut total_removed = 0usize;
    let mut sanity_count = 0usize;
    loop {
        let mut removed_this_time = 0usize;
        let mut i = 0usize;
        while i < opt_context.intermediate.instructions.len() {
            let is_op = opt_context.intermediate.instructions[i].op_cat == EVectorVMOpCategory::Op;
            if is_op {
                let base = usize::from(opt_context.intermediate.instructions[i].reg_ptr_offset);
                let num_in = opt_context.intermediate.instructions[i].num_input_registers as usize;
                let num_out =
                    opt_context.intermediate.instructions[i].num_output_registers as usize;
                let mut required = false;
                for output_idx in 0..num_out {
                    let ssa_reg = opt_context.intermediate.ssa_register_usage_buffer
                        [base + num_in + output_idx];
                    if is_ssa_reg_used_after(opt_context, i + 1, ssa_reg) {
                        required = true;
                        break;
                    }
                }
                if !required {
                    opt_context.intermediate.instructions.remove(i);
                    removed_this_time += 1;
                    total_removed += 1;
                    i = 1;
                    continue;
                }
            }
            i += 1;
        }
        sanity_count += 1;
        if sanity_count >= 16384 {
            return Err(VVM_OPT_ERR_REDUNDANT_INSTRUCTION);
        }
        if removed_this_time == 0 {
            break;
        }
    }
    Ok(total_removed)
}

/// Step 7: Remove bitcast instructions (`iasf`/`fasi`) and forward their input registers.
fn remove_casts(opt_context: &mut FVectorVMOptimizerContext) {
    let mut cast_idx = 0usize;
    while cast_idx < opt_context.intermediate.instructions.len() {
        let op = opt_context.intermediate.instructions[cast_idx].op_code;
        if op == EVectorVMOp::iasf || op == EVectorVMOp::fasi {
            let reg_ptr =
                usize::from(opt_context.intermediate.instructions[cast_idx].reg_ptr_offset);
            let cast_in_ssa = opt_context.intermediate.ssa_register_usage_buffer[reg_ptr];
            let cast_out_ssa = opt_context.intermediate.ssa_register_usage_buffer[reg_ptr + 1];
            let cast_in_reg = opt_context.intermediate.register_usage_buffer[reg_ptr];
            let cast_in_type = opt_context.intermediate.register_usage_type[reg_ptr];
            let cast_out_type = opt_context.intermediate.register_usage_type[reg_ptr + 1];
            for ins_idx in (cast_idx + 1)..opt_context.intermediate.instructions.len() {
                let ins_ptr =
                    usize::from(opt_context.intermediate.instructions[ins_idx].reg_ptr_offset);
                let num_in =
                    opt_context.intermediate.instructions[ins_idx].num_input_registers as usize;
                for i in 0..num_in {
                    let ssa = opt_context.intermediate.ssa_register_usage_buffer[ins_ptr + i];
                    let rtype = opt_context.intermediate.register_usage_type[ins_ptr + i];
                    if ssa == cast_out_ssa && rtype == cast_out_type {
                        opt_context.intermediate.ssa_register_usage_buffer[ins_ptr + i] =
                            cast_in_ssa;
                        opt_context.intermediate.register_usage_buffer[ins_ptr + i] = cast_in_reg;
                        opt_context.intermediate.register_usage_type[ins_ptr + i] = cast_in_type;
                    }
                }
            }
            opt_context.intermediate.instructions.remove(cast_idx);
            continue;
        }
        cast_idx += 1;
    }
}

/// Step 8: Replace direct temp uses of inputs with `VVM_RT_INPUT` and insert `half_to_float`.
fn remap_direct_inputs(opt_context: &mut FVectorVMOptimizerContext) -> i32 {
    let mut one_past_last_input_idx: i32 = -1;
    let mut i = 0usize;
    while i < opt_context.intermediate.instructions.len() {
        if opt_context.intermediate.instructions[i].op_cat != EVectorVMOpCategory::Input {
            i += 1;
            continue;
        }
        one_past_last_input_idx = (i + 1) as i32;
        let input_op = opt_context.intermediate.instructions[i].op_code;
        let input_orig_idx = opt_context.intermediate.instructions[i].index as u16;
        let input_reg_ptr = usize::from(opt_context.intermediate.instructions[i].reg_ptr_offset);
        let input_ssa = opt_context.intermediate.ssa_register_usage_buffer[input_reg_ptr];
        let mut j = i + 1;
        while j < opt_context.intermediate.instructions.len() {
            let op_cat = opt_context.intermediate.instructions[j].op_cat;
            match op_cat {
                EVectorVMOpCategory::Input
                | EVectorVMOpCategory::Other
                | EVectorVMOpCategory::Stat => {}
                EVectorVMOpCategory::Output => {
                    let out_ptr =
                        usize::from(opt_context.intermediate.instructions[j].reg_ptr_offset);
                    if opt_context.intermediate.register_usage_type[out_ptr + 1] == VVM_RT_TEMPREG
                        && input_ssa
                            == opt_context.intermediate.ssa_register_usage_buffer[out_ptr + 1]
                    {
                        opt_context.intermediate.ssa_register_usage_buffer[out_ptr + 1] =
                            input_orig_idx;
                        opt_context.intermediate.register_usage_type[out_ptr + 1] = VVM_RT_INPUT;
                        if input_op == EVectorVMOp::inputdata_half {
                            let cur_op = opt_context.intermediate.instructions[j].op_code;
                            if cur_op == EVectorVMOp::outputdata_float {
                                opt_context.intermediate.instructions[j].op_code =
                                    EVectorVMOp::outputdata_float_from_half;
                            } else if cur_op == EVectorVMOp::outputdata_half {
                                opt_context.intermediate.instructions[j].op_code =
                                    EVectorVMOp::outputdata_half_from_half;
                            }
                        }
                    }
                }
                _ => {
                    let num_in =
                        opt_context.intermediate.instructions[j].num_input_registers as usize;
                    let base_ptr =
                        usize::from(opt_context.intermediate.instructions[j].reg_ptr_offset);
                    for k in 0..num_in {
                        let reg_ptr_offset = base_ptr + k;
                        let ssa_idx =
                            opt_context.intermediate.ssa_register_usage_buffer[reg_ptr_offset];
                        if ssa_idx == input_ssa
                            && opt_context.intermediate.register_usage_type[reg_ptr_offset]
                                == VVM_RT_TEMPREG
                        {
                            if matches!(
                                input_op,
                                EVectorVMOp::inputdata_half | EVectorVMOp::inputdata_noadvance_half
                            ) {
                                let found = (0..j).rev().any(|ii| {
                                    let prev = &opt_context.intermediate.instructions[ii];
                                    prev.op_code == EVectorVMOp::half_to_float
                                        && opt_context.intermediate.ssa_register_usage_buffer
                                            [usize::from(prev.reg_ptr_offset) + 1]
                                            == ssa_idx
                                });
                                if !found {
                                    let new_reg_offset =
                                        opt_context.intermediate.num_registers_used as u16;
                                    let dst_orig = opt_context.intermediate.register_usage_buffer
                                        [reg_ptr_offset];
                                    let dst_ssa = opt_context
                                        .intermediate
                                        .ssa_register_usage_buffer[reg_ptr_offset];
                                    opt_context
                                        .intermediate
                                        .register_usage_buffer
                                        .push(input_orig_idx);
                                    opt_context
                                        .intermediate
                                        .register_usage_type
                                        .push(VVM_RT_INPUT);
                                    opt_context
                                        .intermediate
                                        .ssa_register_usage_buffer
                                        .push(input_orig_idx);
                                    opt_context
                                        .intermediate
                                        .register_usage_buffer
                                        .push(dst_orig);
                                    opt_context
                                        .intermediate
                                        .register_usage_type
                                        .push(VVM_RT_TEMPREG);
                                    opt_context
                                        .intermediate
                                        .ssa_register_usage_buffer
                                        .push(dst_ssa);
                                    opt_context.intermediate.num_registers_used += 2;
                                    let new_index =
                                        opt_context.intermediate.instructions.len() as i32;
                                    let half_ins = FVectorVMOptimizeInstruction {
                                        op_code: EVectorVMOp::half_to_float,
                                        op_cat: op_category(EVectorVMOp::half_to_float),
                                        index: new_index,
                                        reg_ptr_offset: new_reg_offset,
                                        num_input_registers: 1,
                                        num_output_registers: 1,
                                        ..FVectorVMOptimizeInstruction::default()
                                    };
                                    opt_context.intermediate.instructions.insert(j, half_ins);
                                    j += 1;
                                    break;
                                }
                            } else {
                                opt_context.intermediate.ssa_register_usage_buffer
                                    [reg_ptr_offset] = input_orig_idx;
                                opt_context.intermediate.register_usage_type[reg_ptr_offset] =
                                    VVM_RT_INPUT;
                            }
                        }
                    }
                }
            }
            j += 1;
        }
        i += 1;
    }
    if one_past_last_input_idx == -1 {
        one_past_last_input_idx = 0;
    }
    while (one_past_last_input_idx as usize) + 1 < opt_context.intermediate.instructions.len()
        && opt_context.intermediate.instructions[one_past_last_input_idx as usize].op_cat
            == EVectorVMOpCategory::Stat
    {
        one_past_last_input_idx += 1;
    }
    one_past_last_input_idx
}

/// Step 8b: Re-run dead-code elimination for Op-category instructions orphaned by Step 8.
fn prune_orphaned_ops(opt_context: &mut FVectorVMOptimizerContext) {
    loop {
        let mut removed_any = false;
        let mut i = 0usize;
        while i < opt_context.intermediate.instructions.len() {
            if opt_context.intermediate.instructions[i].op_cat != EVectorVMOpCategory::Op {
                i += 1;
                continue;
            }
            let base = usize::from(opt_context.intermediate.instructions[i].reg_ptr_offset);
            let num_in = opt_context.intermediate.instructions[i].num_input_registers as usize;
            let num_out = opt_context.intermediate.instructions[i].num_output_registers as usize;
            let mut any_consumed = false;
            for k in 0..num_out {
                let out_ssa = opt_context.intermediate.ssa_register_usage_buffer[base + num_in + k];
                if out_ssa != 0xFFFF && is_ssa_reg_used_after(opt_context, i + 1, out_ssa) {
                    any_consumed = true;
                    break;
                }
            }
            if !any_consumed {
                opt_context.intermediate.instructions.remove(i);
                removed_any = true;
                continue;
            }
            i += 1;
        }
        if !removed_any {
            break;
        }
    }
}

/// Rebuild the mapping from SSA register to the producer instruction index.
fn set_parent_instruction_indices(opt_context: &mut FVectorVMOptimizerContext) {
    for i in 0..opt_context.intermediate.instructions.len() {
        let ins = &opt_context.intermediate.instructions[i];
        let base = usize::from(ins.reg_ptr_offset);
        let num_in = ins.num_input_registers as usize;
        let num_out = ins.num_output_registers as usize;
        for j in 0..num_out {
            let ssa_reg = opt_context.intermediate.ssa_register_usage_buffer[base + num_in + j];
            if ssa_reg != 0xFFFF {
                opt_context.intermediate.parent_instruction_idx[usize::from(ssa_reg)] = i as u16;
            }
        }
    }
}

/// Collect the sorted list of transitive producer instruction indices feeding `ins_idx`.
fn get_instruction_dependency_chain(
    opt_context: &FVectorVMOptimizerContext,
    ins_idx: usize,
) -> Vec<u16> {
    let mut sorted = Vec::new();
    let mut unsorted = Vec::new();
    let mut checked = 0usize;
    let mut cur_idx = ins_idx;
    loop {
        let ins = &opt_context.intermediate.instructions[cur_idx];
        let base = usize::from(ins.reg_ptr_offset);
        for i in 0..ins.num_input_registers as usize {
            let ssa_reg = opt_context.intermediate.ssa_register_usage_buffer[base + i];
            let reg_type = opt_context.intermediate.register_usage_type[base + i];
            if ssa_reg != 0xFFFF && (reg_type == VVM_RT_TEMPREG || reg_type == VVM_RT_OUTPUT) {
                let parent_idx =
                    opt_context.intermediate.parent_instruction_idx[usize::from(ssa_reg)];
                if !unsorted.contains(&parent_idx) {
                    let pos = sorted.partition_point(|&x| x <= parent_idx);
                    sorted.insert(pos, parent_idx);
                    unsorted.push(parent_idx);
                }
            }
        }
        if checked >= unsorted.len() {
            break;
        }
        cur_idx = usize::from(unsorted[checked]);
        checked += 1;
    }
    sorted
}

/// Return whether `ins_idx` reads any temp or output SSA register.
fn does_instruction_have_dependencies(
    opt_context: &FVectorVMOptimizerContext,
    ins_idx: usize,
) -> bool {
    let ins = &opt_context.intermediate.instructions[ins_idx];
    let base = usize::from(ins.reg_ptr_offset);
    for i in 0..ins.num_input_registers as usize {
        let ssa_reg = opt_context.intermediate.ssa_register_usage_buffer[base + i];
        let reg_type = opt_context.intermediate.register_usage_type[base + i];
        if ssa_reg != 0xFFFF && (reg_type == VVM_RT_TEMPREG || reg_type == VVM_RT_OUTPUT) {
            return true;
        }
    }
    false
}

/// Return whether `ins_idx` directly reads a temp or output register produced by `producer_idx`.
fn does_instruction_read_instruction(
    opt_context: &FVectorVMOptimizerContext,
    ins_idx: usize,
    producer_idx: usize,
) -> bool {
    let ins = &opt_context.intermediate.instructions[ins_idx];
    let base = usize::from(ins.reg_ptr_offset);
    for i in 0..ins.num_input_registers as usize {
        let ssa_reg = opt_context.intermediate.ssa_register_usage_buffer[base + i];
        let reg_type = opt_context.intermediate.register_usage_type[base + i];
        if ssa_reg != 0xFFFF
            && (reg_type == VVM_RT_TEMPREG || reg_type == VVM_RT_OUTPUT)
            && usize::from(opt_context.intermediate.parent_instruction_idx[usize::from(ssa_reg)])
                == producer_idx
        {
            return true;
        }
    }
    false
}

/// Step 9: Hoist `acquireindex` instructions and their dependency chains as early as possible.
fn reorder_acquire_index(
    opt_context: &mut FVectorVMOptimizerContext,
    one_past_last_input_idx: i32,
) {
    let mut lowest_idx = one_past_last_input_idx.max(0) as usize;
    let num_ins = opt_context.intermediate.instructions.len();
    for i in 0..num_ins {
        if opt_context.intermediate.instructions[i].op_code != EVectorVMOp::acquireindex {
            continue;
        }
        let chain = get_instruction_dependency_chain(opt_context, i);
        for &dep in &chain {
            let dep_idx = usize::from(dep);
            if dep_idx > lowest_idx {
                if opt_context.intermediate.instructions[dep_idx].op_code
                    == EVectorVMOp::external_func_call
                {
                    let mut next_lowest = lowest_idx;
                    for (k, ins_k) in opt_context.intermediate.instructions[lowest_idx..dep_idx]
                        .iter()
                        .enumerate()
                    {
                        if ins_k.op_code == EVectorVMOp::external_func_call {
                            next_lowest = lowest_idx + k + 1;
                        }
                    }
                    lowest_idx = next_lowest;
                }
                let temp = opt_context.intermediate.instructions.remove(dep_idx);
                opt_context
                    .intermediate
                    .instructions
                    .insert(lowest_idx, temp);
                set_parent_instruction_indices(opt_context);
            }
            lowest_idx += 1;
        }
        if lowest_idx < i {
            let temp = opt_context.intermediate.instructions.remove(i);
            opt_context
                .intermediate
                .instructions
                .insert(lowest_idx, temp);
            lowest_idx += 1;
            set_parent_instruction_indices(opt_context);
        }
    }
}

/// Step 10: Move each output instruction right after the last instruction touching its source SSA.
fn reorder_outputs(opt_context: &mut FVectorVMOptimizerContext) {
    let num_ins = opt_context.intermediate.instructions.len();
    for output_ins_idx in 0..num_ins {
        if opt_context.intermediate.instructions[output_ins_idx].op_cat
            != EVectorVMOpCategory::Output
        {
            continue;
        }
        let out_ptr =
            usize::from(opt_context.intermediate.instructions[output_ins_idx].reg_ptr_offset);
        let idx_reg = opt_context.intermediate.ssa_register_usage_buffer[out_ptr];
        let src_reg = opt_context.intermediate.ssa_register_usage_buffer[out_ptr + 1];
        let acquire_idx_ins = opt_context
            .intermediate
            .parent_instruction_idx
            .get(usize::from(idx_reg))
            .copied()
            .unwrap_or(0) as usize;
        let mut insertion_idx: Option<usize> = None;
        for i in (acquire_idx_ins..output_ins_idx).rev() {
            let ins = &opt_context.intermediate.instructions[i];
            let base = usize::from(ins.reg_ptr_offset);
            let total = (ins.num_input_registers + ins.num_output_registers) as usize;
            if (0..total)
                .any(|j| opt_context.intermediate.ssa_register_usage_buffer[base + j] == src_reg)
            {
                insertion_idx = Some(i + 1);
                break;
            }
        }
        if let Some(target) = insertion_idx
            && target + 1 < num_ins
            && output_ins_idx > target
        {
            let temp = opt_context.intermediate.instructions.remove(output_ins_idx);
            opt_context.intermediate.instructions.insert(target, temp);
            set_parent_instruction_indices(opt_context);
        }
    }
}

/// Step 11: Push dependent-less Op instructions down directly before their first reader.
fn reorder_independent_ops(opt_context: &mut FVectorVMOptimizerContext) {
    let mut last_swap = 0xFFFFusize;
    let mut i = 0usize;
    while i < opt_context.intermediate.instructions.len() {
        let skip_swap = last_swap;
        last_swap = 0xFFFF;
        if opt_context.intermediate.instructions[i].op_cat == EVectorVMOpCategory::Op
            && !does_instruction_have_dependencies(opt_context, i)
        {
            let mut moved = false;
            for j in (i + 1)..opt_context.intermediate.instructions.len() {
                if does_instruction_read_instruction(opt_context, j, i) {
                    if j > i + 1 && j != skip_swap {
                        let temp = opt_context.intermediate.instructions.remove(i);
                        opt_context.intermediate.instructions.insert(j - 1, temp);
                        last_swap = j;
                        set_parent_instruction_indices(opt_context);
                        moved = true;
                    }
                    break;
                }
            }
            if moved {
                continue;
            }
        }
        i += 1;
    }
}

/// Compute the Step 12 sort key for grouping contiguous output instructions.
fn output_ins_sort_key(ssa_regs: &[u16], ins: &FVectorVMOptimizeInstruction) -> u64 {
    let op_diff =
        u64::from(ins.op_code as u8).wrapping_sub(u64::from(EVectorVMOp::outputdata_float as u8));
    op_diff
        .wrapping_shl(62)
        .wrapping_add(u64::from(ins.data_set_idx) << 48)
        .wrapping_add(u64::from(ssa_regs[usize::from(ins.reg_ptr_offset)]) << 16)
        .wrapping_add(u64::from(ins.dst_reg_idx))
}

/// Step 12: Sort contiguous runs of output instructions to enable output batching.
fn group_and_sort_outputs(opt_context: &mut FVectorVMOptimizerContext) {
    let mut i = 0usize;
    let num_ins = opt_context.intermediate.instructions.len();
    while i < num_ins {
        if opt_context.intermediate.instructions[i].op_cat == EVectorVMOpCategory::Output {
            for j in (i + 1)..num_ins {
                if opt_context.intermediate.instructions[j].op_cat != EVectorVMOpCategory::Output {
                    if j - i > 1 {
                        let slice = &mut opt_context.intermediate.instructions[i..j];
                        loop {
                            let mut sorted = true;
                            for k in 0..(slice.len() - 1) {
                                let k0 = output_ins_sort_key(
                                    &opt_context.intermediate.ssa_register_usage_buffer,
                                    &slice[k],
                                );
                                let k1 = output_ins_sort_key(
                                    &opt_context.intermediate.ssa_register_usage_buffer,
                                    &slice[k + 1],
                                );
                                if k1 < k0 {
                                    slice.swap(k, k + 1);
                                    sorted = false;
                                }
                            }
                            if sorted {
                                break;
                            }
                        }
                        i = j;
                    }
                    break;
                }
            }
        }
        i += 1;
    }
}

/// Step 13: Identify candidate `exec_index`, adjacent same-input, and producer-consumer pairs.
fn find_mergable_ops(opt_context: &FVectorVMOptimizerContext) -> Vec<FMergableOp> {
    let mut mergable = Vec::new();
    let instructions = &opt_context.intermediate.instructions;
    let reg_types = &opt_context.intermediate.register_usage_type;
    let reg_buf = &opt_context.intermediate.register_usage_buffer;
    let ssa_buf = &opt_context.intermediate.ssa_register_usage_buffer;
    for i in 0..instructions.len() {
        let ins = &instructions[i];
        if ins.op_code == EVectorVMOp::exec_index {
            let exec_ssa = ssa_buf[usize::from(ins.reg_ptr_offset)];
            let mut ins_merge_idx: Option<usize> = None;
            let mut can_merge = true;
            for (j, ins2) in instructions.iter().enumerate().skip(i + 1) {
                let base2 = usize::from(ins2.reg_ptr_offset);
                for k in 0..ins2.num_input_registers as usize {
                    if reg_types[base2 + k] == VVM_RT_TEMPREG && ssa_buf[base2 + k] == exec_ssa {
                        if matches!(ins2.op_code, EVectorVMOp::i2f | EVectorVMOp::addi)
                            && ins_merge_idx.is_none()
                        {
                            ins_merge_idx = Some(j);
                            break;
                        }
                        can_merge = false;
                        break;
                    }
                }
                if !can_merge {
                    break;
                }
            }
            if can_merge && let Some(j) = ins_merge_idx {
                mergable.push(FMergableOp {
                    ins_idx0: i,
                    ins_idx1: j,
                    merge_type: 0,
                });
            }
        } else if ins.op_cat == EVectorVMOpCategory::Op {
            if i + 1 < instructions.len() {
                let ins2 = &instructions[i + 1];
                if ins2.op_cat == EVectorVMOpCategory::Op
                    && ins.num_input_registers > 0
                    && ins.num_input_registers == ins2.num_input_registers
                {
                    let mut same_inputs = true;
                    for k in 0..ins.num_input_registers as usize {
                        let r0 = usize::from(ins.reg_ptr_offset) + k;
                        let r1 = usize::from(ins2.reg_ptr_offset) + k;
                        let rt = reg_types[r0];
                        let buf = if rt == VVM_RT_CONST { reg_buf } else { ssa_buf };
                        if rt != reg_types[r1] || buf[r0] != buf[r1] {
                            same_inputs = false;
                            break;
                        }
                    }
                    if same_inputs {
                        mergable.push(FMergableOp {
                            ins_idx0: i + 1,
                            ins_idx1: i,
                            merge_type: -1,
                        });
                    }
                }
            }
            for j in (i + 1)..instructions.len() {
                let ins2 = &instructions[j];
                if ins2.op_cat != EVectorVMOpCategory::Op || ins2.num_input_registers >= 4 {
                    continue;
                }
                let mut reg_match_mask = 0i32;
                let mut valid_match = true;
                let base0 = usize::from(ins.reg_ptr_offset);
                let base1 = usize::from(ins2.reg_ptr_offset);
                for k in 0..ins.num_output_registers as usize {
                    let out_idx = base0 + ins.num_input_registers as usize + k;
                    if reg_types[out_idx] != VVM_RT_TEMPREG {
                        continue;
                    }
                    let out_ssa = ssa_buf[out_idx];
                    for ii in 0..ins2.num_input_registers as usize {
                        if reg_types[base1 + ii] == VVM_RT_TEMPREG && ssa_buf[base1 + ii] == out_ssa
                        {
                            if reg_match_mask == 0 {
                                reg_match_mask = 1 << ii;
                            } else {
                                valid_match = false;
                                break;
                            }
                        }
                    }
                    if !valid_match {
                        break;
                    }
                }
                if !valid_match || reg_match_mask == 0 {
                    continue;
                }
                let mut can_merge = true;
                for ins3 in &instructions[(j + 1)..] {
                    let base3 = usize::from(ins3.reg_ptr_offset);
                    for ii in 0..ins.num_output_registers as usize {
                        let out_ssa = ssa_buf[base0 + ins.num_input_registers as usize + ii];
                        for jj in 0..ins3.num_input_registers as usize {
                            if reg_types[base3 + jj] == VVM_RT_TEMPREG
                                && ssa_buf[base3 + jj] == out_ssa
                            {
                                can_merge = false;
                                break;
                            }
                        }
                        if !can_merge {
                            break;
                        }
                    }
                    if !can_merge {
                        break;
                    }
                }
                if can_merge && j > i + 1 {
                    for ins_mid in &instructions[(i + 1)..j] {
                        let base_mid = usize::from(ins_mid.reg_ptr_offset);
                        for oi in 0..ins.num_output_registers as usize {
                            let out_ssa = ssa_buf[base0 + ins.num_input_registers as usize + oi];
                            for ii in 0..ins_mid.num_input_registers as usize {
                                if out_ssa == ssa_buf[base_mid + ii] {
                                    can_merge = false;
                                    break;
                                }
                            }
                            if !can_merge {
                                break;
                            }
                        }
                        if !can_merge {
                            break;
                        }
                    }
                }
                if can_merge {
                    mergable.push(FMergableOp {
                        ins_idx0: i,
                        ins_idx1: j,
                        merge_type: reg_match_mask,
                    });
                }
            }
        }
    }
    mergable
}

/// Return whether the output SSA of `ins0` appears more than once in `ins1` registers.
fn reg_dupe_check(
    opt_context: &FVectorVMOptimizerContext,
    ins0_idx: usize,
    ins0_out_reg_idx: usize,
    ins1_idx: usize,
    first_reg_idx: usize,
    last_reg_idx: usize,
) -> bool {
    let ins0 = &opt_context.intermediate.instructions[ins0_idx];
    let ins1 = &opt_context.intermediate.instructions[ins1_idx];
    let out_ssa = opt_context.intermediate.ssa_register_usage_buffer
        [usize::from(ins0.reg_ptr_offset) + ins0_out_reg_idx];
    let base1 = usize::from(ins1.reg_ptr_offset);
    let ssa = &opt_context.intermediate.ssa_register_usage_buffer;
    let rtype = &opt_context.intermediate.register_usage_type;
    for i in first_reg_idx..last_reg_idx {
        if ssa[base1 + i] == out_ssa && rtype[base1 + i] == VVM_RT_TEMPREG {
            for j in (i + 1)..=last_reg_idx {
                if ssa[base1 + i] == ssa[base1 + j] && rtype[base1 + i] == rtype[base1 + j] {
                    return true;
                }
            }
        }
    }
    false
}

/// Return whether operand `slot0` of `ins0` matches operand `slot1` of `ins1` in SSA and type.
fn reg_match(
    opt_context: &FVectorVMOptimizerContext,
    ins0_idx: usize,
    slot0: usize,
    ins1_idx: usize,
    slot1: usize,
) -> bool {
    let p0 = usize::from(opt_context.intermediate.instructions[ins0_idx].reg_ptr_offset) + slot0;
    let p1 = usize::from(opt_context.intermediate.instructions[ins1_idx].reg_ptr_offset) + slot1;
    let (Some(&s0), Some(&s1)) = (
        opt_context.intermediate.ssa_register_usage_buffer.get(p0),
        opt_context.intermediate.ssa_register_usage_buffer.get(p1),
    ) else {
        return false;
    };
    s0 == s1
        && opt_context.intermediate.register_usage_type.get(p0)
            == opt_context.intermediate.register_usage_type.get(p1)
}

/// Reserve `count` register slots and return their starting offset in the usage buffers.
fn reserve_merged_regs(opt_context: &mut FVectorVMOptimizerContext, count: usize) -> u16 {
    let start = opt_context.intermediate.num_registers_used as u16;
    let new_len = usize::from(start) + count;
    opt_context
        .intermediate
        .register_usage_buffer
        .resize(new_len, 0);
    opt_context
        .intermediate
        .ssa_register_usage_buffer
        .resize(new_len, 0);
    opt_context
        .intermediate
        .register_usage_type
        .resize(new_len, 0);
    opt_context.intermediate.num_registers_used += count as u32;
    start
}

/// Copy one register slot from `src_ins_idx[src_slot]` into `dst_offset + dst_slot`.
fn copy_reg_slot(
    opt_context: &mut FVectorVMOptimizerContext,
    dst_offset: u16,
    dst_slot: usize,
    src_ins_idx: usize,
    src_slot: usize,
) {
    let src =
        usize::from(opt_context.intermediate.instructions[src_ins_idx].reg_ptr_offset) + src_slot;
    let dst = usize::from(dst_offset) + dst_slot;
    opt_context.intermediate.ssa_register_usage_buffer[dst] =
        opt_context.intermediate.ssa_register_usage_buffer[src];
    opt_context.intermediate.register_usage_buffer[dst] =
        opt_context.intermediate.register_usage_buffer[src];
    opt_context.intermediate.register_usage_type[dst] =
        opt_context.intermediate.register_usage_type[src];
}

/// Write merged opcode metadata and register slice onto `ins1`, marking `ins0` merged.
fn commit_merged_ins(
    opt_context: &mut FVectorVMOptimizerContext,
    ins0_idx: usize,
    ins1_idx: usize,
    new_op: EVectorVMOp,
    num_in: i32,
    num_out: i32,
    new_reg_offset: u16,
) {
    opt_context.intermediate.instructions[ins0_idx].ins_merged_idx = ins1_idx as i32;
    let ins1 = &mut opt_context.intermediate.instructions[ins1_idx];
    ins1.op_code = new_op;
    ins1.num_input_registers = num_in;
    ins1.num_output_registers = num_out;
    ins1.reg_ptr_offset = new_reg_offset;
}

/// Apply one `exec_index` fusion pair (`exec_indexf` or `exec_index_addi`).
fn merge_exec_index_pair(
    opt_context: &mut FVectorVMOptimizerContext,
    ins0_idx: usize,
    ins1_idx: usize,
) {
    let op1 = opt_context.intermediate.instructions[ins1_idx].op_code;
    if op1 == EVectorVMOp::i2f {
        let offset = reserve_merged_regs(opt_context, 1);
        copy_reg_slot(opt_context, offset, 0, ins1_idx, 1);
        commit_merged_ins(
            opt_context,
            ins0_idx,
            ins1_idx,
            EVectorVMOp::exec_indexf,
            0,
            1,
            offset,
        );
    } else if op1 == EVectorVMOp::addi {
        let offset = reserve_merged_regs(opt_context, 2);
        if !(reg_match(opt_context, ins0_idx, 1, ins1_idx, 0)
            && reg_match(opt_context, ins0_idx, 1, ins1_idx, 1))
        {
            let other = if reg_match(opt_context, ins0_idx, 0, ins1_idx, 0) {
                1
            } else {
                0
            };
            copy_reg_slot(opt_context, offset, 0, ins1_idx, other);
            copy_reg_slot(opt_context, offset, 1, ins1_idx, 2);
            commit_merged_ins(
                opt_context,
                ins0_idx,
                ins1_idx,
                EVectorVMOp::exec_index_addi,
                1,
                1,
                offset,
            );
        }
    }
}

/// Apply compare+select and compare+logic merges.
fn merge_compare_pair(
    opt_context: &mut FVectorVMOptimizerContext,
    ins0_idx: usize,
    ins1_idx: usize,
    merge_type: i32,
) -> bool {
    let op0 = opt_context.intermediate.instructions[ins0_idx].op_code;
    let op1 = opt_context.intermediate.instructions[ins1_idx].op_code;
    if merge_type == 1 && op1 == EVectorVMOp::select {
        let (new_op, swap_cmp, reverse_in) = match op0 {
            EVectorVMOp::cmplt => (EVectorVMOp::cmplt_select, false, false),
            EVectorVMOp::cmple => (EVectorVMOp::cmple_select, false, false),
            EVectorVMOp::cmpgt => (EVectorVMOp::cmplt_select, true, false),
            EVectorVMOp::cmpge => (EVectorVMOp::cmple_select, true, false),
            EVectorVMOp::cmpeq => (EVectorVMOp::cmpeq_select, false, false),
            EVectorVMOp::cmpneq => (EVectorVMOp::cmpeq_select, false, true),
            EVectorVMOp::cmplti => (EVectorVMOp::cmplti_select, false, false),
            EVectorVMOp::cmplei => (EVectorVMOp::cmplei_select, false, false),
            EVectorVMOp::cmpgti => (EVectorVMOp::cmplei_select, false, true),
            EVectorVMOp::cmpgei => (EVectorVMOp::cmplti_select, false, true),
            EVectorVMOp::cmpeqi => (EVectorVMOp::cmpeqi_select, false, false),
            EVectorVMOp::cmpneqi => (EVectorVMOp::cmpeqi_select, false, true),
            _ => return false,
        };
        let offset = reserve_merged_regs(opt_context, 5);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, usize::from(swap_cmp));
        copy_reg_slot(opt_context, offset, 1, ins0_idx, usize::from(!swap_cmp));
        copy_reg_slot(
            opt_context,
            offset,
            2,
            ins1_idx,
            if reverse_in { 2 } else { 1 },
        );
        copy_reg_slot(
            opt_context,
            offset,
            3,
            ins1_idx,
            if reverse_in { 1 } else { 2 },
        );
        copy_reg_slot(opt_context, offset, 4, ins1_idx, 3);
        commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 4, 1, offset);
        return true;
    }
    if merge_type >= 1 && matches!(op1, EVectorVMOp::logic_and | EVectorVMOp::logic_or) {
        let is_and = op1 == EVectorVMOp::logic_and;
        let new_op = match op0 {
            EVectorVMOp::cmplt => {
                if is_and {
                    EVectorVMOp::cmplt_logic_and
                } else {
                    EVectorVMOp::cmplt_logic_or
                }
            }
            EVectorVMOp::cmple => {
                if is_and {
                    EVectorVMOp::cmple_logic_and
                } else {
                    EVectorVMOp::cmple_logic_or
                }
            }
            EVectorVMOp::cmpgt => {
                if is_and {
                    EVectorVMOp::cmpgt_logic_and
                } else {
                    EVectorVMOp::cmpgt_logic_or
                }
            }
            EVectorVMOp::cmpge => {
                if is_and {
                    EVectorVMOp::cmpge_logic_and
                } else {
                    EVectorVMOp::cmpge_logic_or
                }
            }
            EVectorVMOp::cmpeq => {
                if is_and {
                    EVectorVMOp::cmpeq_logic_and
                } else {
                    EVectorVMOp::cmpeq_logic_or
                }
            }
            EVectorVMOp::cmpneq => {
                if is_and {
                    EVectorVMOp::cmpne_logic_and
                } else {
                    EVectorVMOp::cmpne_logic_or
                }
            }
            EVectorVMOp::cmplti => {
                if is_and {
                    EVectorVMOp::cmplti_logic_and
                } else {
                    EVectorVMOp::cmplti_logic_or
                }
            }
            EVectorVMOp::cmplei => {
                if is_and {
                    EVectorVMOp::cmplei_logic_and
                } else {
                    EVectorVMOp::cmplei_logic_or
                }
            }
            EVectorVMOp::cmpgti => {
                if is_and {
                    EVectorVMOp::cmpgti_logic_and
                } else {
                    EVectorVMOp::cmpgti_logic_or
                }
            }
            EVectorVMOp::cmpgei => {
                if is_and {
                    EVectorVMOp::cmpgei_logic_and
                } else {
                    EVectorVMOp::cmpgei_logic_or
                }
            }
            EVectorVMOp::cmpeqi => {
                if is_and {
                    EVectorVMOp::cmpeqi_logic_and
                } else {
                    EVectorVMOp::cmpeqi_logic_or
                }
            }
            EVectorVMOp::cmpneqi => {
                if is_and {
                    EVectorVMOp::cmpnei_logic_and
                } else {
                    EVectorVMOp::cmpnei_logic_or
                }
            }
            _ => return false,
        };
        let offset = reserve_merged_regs(opt_context, 4);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
        let other = if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
            1
        } else {
            0
        };
        copy_reg_slot(opt_context, offset, 2, ins1_idx, other);
        copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
        commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 3, 1, offset);
        return true;
    }
    false
}

/// Apply `mad` and `mul` producer merges.
fn merge_mad_or_mul_pair(
    opt_context: &mut FVectorVMOptimizerContext,
    ins0_idx: usize,
    ins1_idx: usize,
    merge_type: i32,
) -> bool {
    let op0 = opt_context.intermediate.instructions[ins0_idx].op_code;
    let op1 = opt_context.intermediate.instructions[ins1_idx].op_code;
    if merge_type >= 1 && op0 == EVectorVMOp::mad {
        match op1 {
            EVectorVMOp::mad => {
                if !reg_dupe_check(opt_context, ins0_idx, 3, ins1_idx, 0, 3) {
                    let offset = reserve_merged_regs(opt_context, 6);
                    copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                    copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
                    copy_reg_slot(opt_context, offset, 2, ins0_idx, 2);
                    let new_op = if reg_match(opt_context, ins0_idx, 3, ins1_idx, 2) {
                        copy_reg_slot(opt_context, offset, 3, ins1_idx, 0);
                        copy_reg_slot(opt_context, offset, 4, ins1_idx, 1);
                        EVectorVMOp::mad_mad0
                    } else {
                        let s = if reg_match(opt_context, ins0_idx, 3, ins1_idx, 0) {
                            1
                        } else {
                            0
                        };
                        copy_reg_slot(opt_context, offset, 3, ins1_idx, s);
                        copy_reg_slot(opt_context, offset, 4, ins1_idx, 2);
                        EVectorVMOp::mad_mad1
                    };
                    copy_reg_slot(opt_context, offset, 5, ins1_idx, 3);
                    commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 5, 1, offset);
                }
            }
            EVectorVMOp::add | EVectorVMOp::mul | EVectorVMOp::sub => {
                let mut new_op = match op1 {
                    EVectorVMOp::add => EVectorVMOp::mad_add,
                    EVectorVMOp::mul => EVectorVMOp::mad_mul,
                    _ => EVectorVMOp::mad_sub0,
                };
                let offset = reserve_merged_regs(opt_context, 5);
                copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
                copy_reg_slot(opt_context, offset, 2, ins0_idx, 2);
                if reg_match(opt_context, ins0_idx, 3, ins1_idx, 0) {
                    copy_reg_slot(opt_context, offset, 3, ins1_idx, 1);
                } else {
                    if new_op == EVectorVMOp::mad_sub0 {
                        new_op = EVectorVMOp::mad_sub1;
                    }
                    copy_reg_slot(opt_context, offset, 3, ins1_idx, 0);
                }
                copy_reg_slot(opt_context, offset, 4, ins1_idx, 2);
                commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 4, 1, offset);
            }
            EVectorVMOp::sqrt => {
                let offset = reserve_merged_regs(opt_context, 4);
                copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
                copy_reg_slot(opt_context, offset, 2, ins0_idx, 2);
                copy_reg_slot(opt_context, offset, 3, ins1_idx, 1);
                commit_merged_ins(
                    opt_context,
                    ins0_idx,
                    ins1_idx,
                    EVectorVMOp::mad_sqrt,
                    3,
                    1,
                    offset,
                );
            }
            _ => {}
        }
        return true;
    }
    if op0 == EVectorVMOp::mul {
        if merge_type >= 1 {
            match op1 {
                EVectorVMOp::mad => {
                    let offset = reserve_merged_regs(opt_context, 5);
                    copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                    copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
                    let mut new_op = EVectorVMOp::done;
                    if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
                        new_op = EVectorVMOp::mul_mad0;
                        copy_reg_slot(opt_context, offset, 2, ins1_idx, 1);
                        copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
                    } else if reg_match(opt_context, ins0_idx, 2, ins1_idx, 1) {
                        new_op = EVectorVMOp::mul_mad0;
                        copy_reg_slot(opt_context, offset, 2, ins1_idx, 0);
                        copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
                    } else if reg_match(opt_context, ins0_idx, 2, ins1_idx, 2) {
                        new_op = EVectorVMOp::mul_mad1;
                        copy_reg_slot(opt_context, offset, 2, ins1_idx, 0);
                        copy_reg_slot(opt_context, offset, 3, ins1_idx, 1);
                    }
                    copy_reg_slot(opt_context, offset, 4, ins1_idx, 3);
                    if new_op != EVectorVMOp::done {
                        commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 4, 1, offset);
                    }
                }
                EVectorVMOp::add | EVectorVMOp::sub | EVectorVMOp::mul | EVectorVMOp::max => {
                    if op1 == EVectorVMOp::max && !reg_match(opt_context, ins0_idx, 2, ins1_idx, 0)
                    {
                        return true;
                    }
                    let mut new_op = match op1 {
                        EVectorVMOp::add => EVectorVMOp::mul_add,
                        EVectorVMOp::sub => EVectorVMOp::mul_sub0,
                        EVectorVMOp::mul => EVectorVMOp::mul_mul,
                        _ => EVectorVMOp::mul_max,
                    };
                    if !reg_dupe_check(opt_context, ins0_idx, 2, ins1_idx, 0, 1) {
                        let offset = reserve_merged_regs(opt_context, 4);
                        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                        copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
                        if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
                            copy_reg_slot(opt_context, offset, 2, ins1_idx, 1);
                        } else {
                            copy_reg_slot(opt_context, offset, 2, ins1_idx, 0);
                            if new_op == EVectorVMOp::mul_sub0 {
                                new_op = EVectorVMOp::mul_sub1;
                            }
                        }
                        copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
                        commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 3, 1, offset);
                    }
                }
                _ => {}
            }
        } else if merge_type == -1 && op1 == EVectorVMOp::mul {
            let offset = reserve_merged_regs(opt_context, 4);
            copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
            copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
            copy_reg_slot(opt_context, offset, 2, ins0_idx, 2);
            copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
            commit_merged_ins(
                opt_context,
                ins0_idx,
                ins1_idx,
                EVectorVMOp::mul_2x,
                2,
                2,
                offset,
            );
        }
        return true;
    }
    false
}

/// Apply remaining 2-instruction arithmetic, cast, select, and bitop merges.
fn merge_other_pair(
    opt_context: &mut FVectorVMOptimizerContext,
    ins0_idx: usize,
    ins1_idx: usize,
    merge_type: i32,
) {
    let op0 = opt_context.intermediate.instructions[ins0_idx].op_code;
    let op1 = opt_context.intermediate.instructions[ins1_idx].op_code;
    if merge_type >= 1 && op0 == EVectorVMOp::add {
        if op1 == EVectorVMOp::mad {
            if reg_match(opt_context, ins0_idx, 2, ins1_idx, 2)
                && !reg_dupe_check(opt_context, ins0_idx, 2, ins1_idx, 0, 2)
            {
                let offset = reserve_merged_regs(opt_context, 5);
                copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
                copy_reg_slot(opt_context, offset, 2, ins1_idx, 0);
                copy_reg_slot(opt_context, offset, 3, ins1_idx, 1);
                copy_reg_slot(opt_context, offset, 4, ins1_idx, 3);
                commit_merged_ins(
                    opt_context,
                    ins0_idx,
                    ins1_idx,
                    EVectorVMOp::add_mad1,
                    4,
                    1,
                    offset,
                );
            }
        } else if op1 == EVectorVMOp::add {
            let offset = reserve_merged_regs(opt_context, 4);
            copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
            copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
            let s = if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
                1
            } else {
                0
            };
            copy_reg_slot(opt_context, offset, 2, ins1_idx, s);
            copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
            commit_merged_ins(
                opt_context,
                ins0_idx,
                ins1_idx,
                EVectorVMOp::add_add,
                3,
                1,
                offset,
            );
        }
    } else if merge_type >= 1 && op0 == EVectorVMOp::sub {
        if op1 == EVectorVMOp::cmplt && merge_type == 2 {
            let offset = reserve_merged_regs(opt_context, 4);
            copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
            copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
            copy_reg_slot(opt_context, offset, 2, ins1_idx, 0);
            copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
            commit_merged_ins(
                opt_context,
                ins0_idx,
                ins1_idx,
                EVectorVMOp::sub_cmplt1,
                3,
                1,
                offset,
            );
        } else if op1 == EVectorVMOp::neg {
            let offset = reserve_merged_regs(opt_context, 3);
            copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
            copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
            copy_reg_slot(opt_context, offset, 2, ins1_idx, 1);
            commit_merged_ins(
                opt_context,
                ins0_idx,
                ins1_idx,
                EVectorVMOp::sub_neg,
                2,
                1,
                offset,
            );
        } else if op1 == EVectorVMOp::mul {
            let offset = reserve_merged_regs(opt_context, 4);
            copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
            copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
            let s = if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
                1
            } else {
                0
            };
            copy_reg_slot(opt_context, offset, 2, ins1_idx, s);
            copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
            commit_merged_ins(
                opt_context,
                ins0_idx,
                ins1_idx,
                EVectorVMOp::sub_mul,
                3,
                1,
                offset,
            );
        }
    } else if op0 == EVectorVMOp::div && merge_type >= 1 {
        match op1 {
            EVectorVMOp::mad => {
                if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0)
                    || reg_match(opt_context, ins0_idx, 2, ins1_idx, 1)
                {
                    let offset = reserve_merged_regs(opt_context, 5);
                    copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                    copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
                    let s = if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
                        1
                    } else {
                        0
                    };
                    copy_reg_slot(opt_context, offset, 2, ins1_idx, s);
                    copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
                    copy_reg_slot(opt_context, offset, 4, ins1_idx, 3);
                    commit_merged_ins(
                        opt_context,
                        ins0_idx,
                        ins1_idx,
                        EVectorVMOp::div_mad0,
                        4,
                        1,
                        offset,
                    );
                }
            }
            EVectorVMOp::f2i => {
                let offset = reserve_merged_regs(opt_context, 3);
                copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
                copy_reg_slot(opt_context, offset, 2, ins1_idx, 1);
                commit_merged_ins(
                    opt_context,
                    ins0_idx,
                    ins1_idx,
                    EVectorVMOp::div_f2i,
                    2,
                    1,
                    offset,
                );
            }
            EVectorVMOp::mul => {
                let offset = reserve_merged_regs(opt_context, 4);
                copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
                let s = if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
                    1
                } else {
                    0
                };
                copy_reg_slot(opt_context, offset, 2, ins1_idx, s);
                copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
                commit_merged_ins(
                    opt_context,
                    ins0_idx,
                    ins1_idx,
                    EVectorVMOp::div_mul,
                    3,
                    1,
                    offset,
                );
            }
            _ => {}
        }
    } else if merge_type >= 1 && op0 == EVectorVMOp::muli && op1 == EVectorVMOp::addi {
        let offset = reserve_merged_regs(opt_context, 4);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
        let s = if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
            1
        } else {
            0
        };
        copy_reg_slot(opt_context, offset, 2, ins1_idx, s);
        copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
        commit_merged_ins(
            opt_context,
            ins0_idx,
            ins1_idx,
            EVectorVMOp::muli_addi,
            3,
            1,
            offset,
        );
    } else if merge_type >= 1
        && op0 == EVectorVMOp::addi
        && matches!(op1, EVectorVMOp::bit_rshift | EVectorVMOp::muli)
    {
        let new_op = if op1 == EVectorVMOp::bit_rshift {
            EVectorVMOp::addi_bit_rshift
        } else {
            EVectorVMOp::addi_muli
        };
        let offset = reserve_merged_regs(opt_context, 4);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
        let s = if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
            1
        } else {
            0
        };
        copy_reg_slot(opt_context, offset, 2, ins1_idx, s);
        copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
        if new_op == EVectorVMOp::addi_muli || reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
            commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 3, 1, offset);
        }
    } else if op0 == EVectorVMOp::b2i && op1 == EVectorVMOp::b2i && merge_type == -1 {
        let offset = reserve_merged_regs(opt_context, 3);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
        copy_reg_slot(opt_context, offset, 2, ins1_idx, 1);
        commit_merged_ins(
            opt_context,
            ins0_idx,
            ins1_idx,
            EVectorVMOp::b2i_2x,
            1,
            2,
            offset,
        );
    } else if op0 == EVectorVMOp::i2f && merge_type >= 1 {
        if op1 == EVectorVMOp::div {
            let offset = reserve_merged_regs(opt_context, 3);
            copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
            let new_op = if reg_match(opt_context, ins0_idx, 1, ins1_idx, 0) {
                copy_reg_slot(opt_context, offset, 1, ins1_idx, 1);
                EVectorVMOp::i2f_div0
            } else {
                copy_reg_slot(opt_context, offset, 1, ins1_idx, 0);
                EVectorVMOp::i2f_div1
            };
            copy_reg_slot(opt_context, offset, 2, ins1_idx, 2);
            commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 2, 1, offset);
        } else if op1 == EVectorVMOp::mul {
            let offset = reserve_merged_regs(opt_context, 3);
            copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
            let s = if reg_match(opt_context, ins0_idx, 1, ins1_idx, 0) {
                1
            } else {
                0
            };
            copy_reg_slot(opt_context, offset, 1, ins1_idx, s);
            copy_reg_slot(opt_context, offset, 2, ins1_idx, 2);
            commit_merged_ins(
                opt_context,
                ins0_idx,
                ins1_idx,
                EVectorVMOp::i2f_mul,
                2,
                1,
                offset,
            );
        } else if op1 == EVectorVMOp::mad {
            let offset = reserve_merged_regs(opt_context, 4);
            let new_op = if reg_match(opt_context, ins0_idx, 1, ins1_idx, 0) {
                copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                copy_reg_slot(opt_context, offset, 1, ins1_idx, 1);
                copy_reg_slot(opt_context, offset, 2, ins1_idx, 2);
                EVectorVMOp::i2f_mad0
            } else if reg_match(opt_context, ins0_idx, 1, ins1_idx, 1) {
                copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
                copy_reg_slot(opt_context, offset, 1, ins1_idx, 0);
                copy_reg_slot(opt_context, offset, 2, ins1_idx, 2);
                EVectorVMOp::i2f_mad0
            } else {
                copy_reg_slot(opt_context, offset, 0, ins1_idx, 0);
                copy_reg_slot(opt_context, offset, 1, ins1_idx, 1);
                copy_reg_slot(opt_context, offset, 2, ins0_idx, 0);
                EVectorVMOp::i2f_mad1
            };
            copy_reg_slot(opt_context, offset, 3, ins1_idx, 3);
            commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 3, 1, offset);
        }
    } else if op0 == EVectorVMOp::f2i && merge_type >= 1 {
        if op1 == EVectorVMOp::select && merge_type == 2 {
            let offset = reserve_merged_regs(opt_context, 4);
            copy_reg_slot(opt_context, offset, 0, ins1_idx, 0);
            copy_reg_slot(opt_context, offset, 1, ins0_idx, 0);
            copy_reg_slot(opt_context, offset, 2, ins1_idx, 2);
            copy_reg_slot(opt_context, offset, 3, ins1_idx, 3);
            commit_merged_ins(
                opt_context,
                ins0_idx,
                ins1_idx,
                EVectorVMOp::f2i_select1,
                3,
                1,
                offset,
            );
        } else if matches!(op1, EVectorVMOp::maxi | EVectorVMOp::addi) {
            let offset = reserve_merged_regs(opt_context, 3);
            copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
            let s = if reg_match(opt_context, ins0_idx, 1, ins1_idx, 0) {
                1
            } else {
                0
            };
            copy_reg_slot(opt_context, offset, 1, ins1_idx, s);
            copy_reg_slot(opt_context, offset, 2, ins1_idx, 2);
            let new_op = if op1 == EVectorVMOp::maxi {
                EVectorVMOp::f2i_maxi
            } else {
                EVectorVMOp::f2i_addi
            };
            commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 2, 1, offset);
        }
    } else if merge_type >= 1 && op0 == EVectorVMOp::bit_and && op1 == EVectorVMOp::i2f {
        let offset = reserve_merged_regs(opt_context, 3);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
        copy_reg_slot(opt_context, offset, 2, ins1_idx, 1);
        commit_merged_ins(
            opt_context,
            ins0_idx,
            ins1_idx,
            EVectorVMOp::bit_and_i2f,
            2,
            1,
            offset,
        );
    } else if op0 == EVectorVMOp::random && op1 == EVectorVMOp::random && merge_type == -1 {
        let offset = reserve_merged_regs(opt_context, 3);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
        copy_reg_slot(opt_context, offset, 2, ins1_idx, 1);
        commit_merged_ins(
            opt_context,
            ins0_idx,
            ins1_idx,
            EVectorVMOp::random_2x,
            1,
            2,
            offset,
        );
    } else if merge_type >= 1
        && op0 == EVectorVMOp::select
        && matches!(op1, EVectorVMOp::mul | EVectorVMOp::add)
    {
        let offset = reserve_merged_regs(opt_context, 5);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
        copy_reg_slot(opt_context, offset, 2, ins0_idx, 2);
        let s = if reg_match(opt_context, ins0_idx, 3, ins1_idx, 0) {
            1
        } else {
            0
        };
        copy_reg_slot(opt_context, offset, 3, ins1_idx, s);
        copy_reg_slot(opt_context, offset, 4, ins1_idx, 2);
        let new_op = if op1 == EVectorVMOp::mul {
            EVectorVMOp::select_mul
        } else {
            EVectorVMOp::select_add
        };
        commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 4, 1, offset);
    } else if ((op0 == EVectorVMOp::cos && op1 == EVectorVMOp::sin)
        || (op0 == EVectorVMOp::sin && op1 == EVectorVMOp::cos))
        && merge_type == -1
    {
        let offset = reserve_merged_regs(opt_context, 3);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        if op0 == EVectorVMOp::sin {
            copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
            copy_reg_slot(opt_context, offset, 2, ins1_idx, 1);
        } else {
            copy_reg_slot(opt_context, offset, 1, ins1_idx, 1);
            copy_reg_slot(opt_context, offset, 2, ins0_idx, 1);
        }
        commit_merged_ins(
            opt_context,
            ins0_idx,
            ins1_idx,
            EVectorVMOp::sin_cos,
            1,
            2,
            offset,
        );
    } else if op0 == EVectorVMOp::neg && op1 == EVectorVMOp::cmplt && merge_type == 1 {
        let offset = reserve_merged_regs(opt_context, 3);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(opt_context, offset, 1, ins1_idx, 1);
        copy_reg_slot(opt_context, offset, 2, ins1_idx, 2);
        commit_merged_ins(
            opt_context,
            ins0_idx,
            ins1_idx,
            EVectorVMOp::neg_cmplt,
            2,
            1,
            offset,
        );
    } else if op0 == EVectorVMOp::random && op1 == EVectorVMOp::add && merge_type >= 1 {
        let offset = reserve_merged_regs(opt_context, 3);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(
            opt_context,
            offset,
            1,
            ins1_idx,
            if merge_type == 1 { 1 } else { 0 },
        );
        copy_reg_slot(opt_context, offset, 2, ins1_idx, 2);
        commit_merged_ins(
            opt_context,
            ins0_idx,
            ins1_idx,
            EVectorVMOp::random_add,
            2,
            1,
            offset,
        );
    } else if op0 == EVectorVMOp::max && op1 == EVectorVMOp::f2i && merge_type == 1 {
        let offset = reserve_merged_regs(opt_context, 3);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
        copy_reg_slot(opt_context, offset, 2, ins1_idx, 1);
        commit_merged_ins(
            opt_context,
            ins0_idx,
            ins1_idx,
            EVectorVMOp::max_f2i,
            2,
            1,
            offset,
        );
    } else if merge_type >= 1 {
        let new_op = match (op0, op1) {
            (EVectorVMOp::bit_rshift, EVectorVMOp::bit_and) => EVectorVMOp::bit_rshift_bit_and,
            (EVectorVMOp::fmod, EVectorVMOp::add) => EVectorVMOp::fmod_add,
            (EVectorVMOp::bit_or, EVectorVMOp::muli) => EVectorVMOp::bit_or_muli,
            (EVectorVMOp::bit_lshift, EVectorVMOp::bit_or) => EVectorVMOp::bit_lshift_bit_or,
            _ => return,
        };
        let offset = reserve_merged_regs(opt_context, 4);
        copy_reg_slot(opt_context, offset, 0, ins0_idx, 0);
        copy_reg_slot(opt_context, offset, 1, ins0_idx, 1);
        let s = if reg_match(opt_context, ins0_idx, 2, ins1_idx, 0) {
            1
        } else {
            0
        };
        copy_reg_slot(opt_context, offset, 2, ins1_idx, s);
        copy_reg_slot(opt_context, offset, 3, ins1_idx, 2);
        commit_merged_ins(opt_context, ins0_idx, ins1_idx, new_op, 3, 1, offset);
    }
}

/// Step 14: Apply all statistically common instruction merges.
fn apply_merges(opt_context: &mut FVectorVMOptimizerContext, mergable: &[FMergableOp]) {
    for pair in mergable {
        if opt_context.intermediate.instructions[pair.ins_idx0].ins_merged_idx != -1
            || opt_context.intermediate.instructions[pair.ins_idx1].ins_merged_idx != -1
        {
            continue;
        }
        if opt_context.intermediate.num_registers_used + 6 >= 0xFFFF {
            break;
        }
        if pair.merge_type == 0 {
            merge_exec_index_pair(opt_context, pair.ins_idx0, pair.ins_idx1);
        } else if !merge_compare_pair(opt_context, pair.ins_idx0, pair.ins_idx1, pair.merge_type)
            && !merge_mad_or_mul_pair(opt_context, pair.ins_idx0, pair.ins_idx1, pair.merge_type)
        {
            merge_other_pair(opt_context, pair.ins_idx0, pair.ins_idx1, pair.merge_type);
        }
    }
}

/// Step 15: Build input/output remap tables and dataset offsets.
fn build_io_remap_tables(opt_context: &mut FVectorVMOptimizerContext) {
    let mut input_regs: Vec<usize> = Vec::new();
    let mut output_regs: Vec<usize> = Vec::new();
    let mut duplicate_inputs: Vec<(i32, i32)> = Vec::new();
    let mut max_input_idx = 0i32;

    for (idx, ins) in opt_context.intermediate.instructions.iter().enumerate() {
        if ins.op_cat == EVectorVMOpCategory::Input {
            let found = input_regs.iter().find(|&&existing| {
                let ex = &opt_context.intermediate.instructions[existing];
                ex.op_code == ins.op_code
                    && ex.data_set_idx == ins.data_set_idx
                    && ex.input_idx == ins.input_idx
            });
            if let Some(&existing) = found {
                duplicate_inputs.push((
                    ins.index,
                    opt_context.intermediate.instructions[existing].index,
                ));
                max_input_idx = max_input_idx.max(ins.index);
            } else {
                input_regs.push(idx);
                max_input_idx = max_input_idx.max(ins.index);
            }
        } else if ins.op_cat == EVectorVMOpCategory::Output {
            let found = output_regs.iter().any(|&existing| {
                let ex = &opt_context.intermediate.instructions[existing];
                ex.op_code == ins.op_code
                    && ex.data_set_idx == ins.data_set_idx
                    && ex.dst_reg_idx == ins.dst_reg_idx
            });
            if !found {
                output_regs.push(idx);
            }
        }
    }

    if !input_regs.is_empty() {
        input_regs.sort_by_key(|&idx| {
            let ins = &opt_context.intermediate.instructions[idx];
            let input_type = u32::from(ins.op_code as u8 - EVectorVMOp::inputdata_float as u8);
            (u32::from(ins.data_set_idx) << 24) | (input_type << 20) | u32::from(ins.input_idx)
        });
        let max_input_ds = input_regs
            .iter()
            .map(|&idx| opt_context.intermediate.instructions[idx].data_set_idx)
            .max()
            .unwrap_or(0);
        let num_ds = usize::from(max_input_ds) + 1;
        let num_in = input_regs.len();
        let mut ssa_input_map = vec![0u16; (max_input_idx + 1) as usize];
        let mut offsets = vec![0u16; num_ds * 8];
        let mut prev_op = EVectorVMOp::inputdata_float;
        let mut prev_ds = 0usize;
        for (i, &ins_idx) in input_regs.iter().enumerate() {
            let ins = &opt_context.intermediate.instructions[ins_idx];
            ssa_input_map[ins.index as usize] = i as u16;
            let ds = usize::from(ins.data_set_idx);
            if ds != prev_ds {
                let end_j = (EVectorVMOp::inputdata_noadvance_half as usize) - (prev_op as usize);
                for j in 0..=end_j {
                    let slot = prev_ds * 8 + j + (prev_op as usize)
                        - (EVectorVMOp::inputdata_float as usize)
                        + 1;
                    offsets[slot] = i as u16;
                }
                for empty_ds in (prev_ds + 1)..ds {
                    for k in 0..8 {
                        offsets[empty_ds * 8 + k] = i as u16;
                    }
                }
                let type_off = (ins.op_code as usize) - (EVectorVMOp::inputdata_float as usize);
                for j in 0..=type_off {
                    offsets[ds * 8 + j] = i as u16;
                }
                prev_op = ins.op_code;
                prev_ds = ds;
            } else if ins.op_code != prev_op {
                for j in ((prev_op as usize) + 1)..=(ins.op_code as usize) {
                    offsets[ds * 8 + j - (EVectorVMOp::inputdata_float as usize)] = i as u16;
                }
                prev_op = ins.op_code;
            }
        }
        let end_j = (EVectorVMOp::inputdata_noadvance_half as usize) - (prev_op as usize);
        for j in 0..=end_j {
            let slot =
                prev_ds * 8 + j + (prev_op as usize) - (EVectorVMOp::inputdata_float as usize) + 1;
            offsets[slot] = num_in as u16;
        }
        for ds in 0..num_ds {
            offsets[ds * 8 + 7] = offsets[ds * 8 + 6] - offsets[ds * 8 + 3];
        }
        for (dup, canonical) in duplicate_inputs {
            ssa_input_map[dup as usize] = ssa_input_map[canonical as usize];
        }
        opt_context.runtime.input_remap_table = input_regs
            .iter()
            .map(|&idx| opt_context.intermediate.instructions[idx].input_idx)
            .collect();
        opt_context.runtime.input_data_set_offsets = offsets;
        opt_context.runtime.num_input_data_sets = num_ds as u16;
        opt_context.runtime.num_inputs_remapped = num_in as u16;
        for i in 0..opt_context.intermediate.num_registers_used as usize {
            if opt_context.intermediate.register_usage_type[i] == VVM_RT_INPUT {
                let ssa = usize::from(opt_context.intermediate.ssa_register_usage_buffer[i]);
                opt_context.intermediate.register_usage_buffer[i] = ssa_input_map[ssa];
            }
        }
    } else {
        opt_context.runtime.num_input_data_sets = 0;
        opt_context.runtime.input_data_set_offsets.clear();
        opt_context.runtime.num_inputs_remapped = 0;
    }

    if !output_regs.is_empty() {
        let largest_serial = output_regs
            .iter()
            .map(|&idx| opt_context.intermediate.instructions[idx].serial_idx)
            .max()
            .unwrap_or(0) as usize;
        let len = largest_serial + 1;
        opt_context.runtime.output_remap_data_set_idx = vec![0u8; len];
        opt_context.runtime.output_remap_data_type = vec![0u16; len];
        opt_context.runtime.output_remap_dst = vec![0xFFFFu16; len];
        for &idx in &output_regs {
            let ins = &opt_context.intermediate.instructions[idx];
            let s = usize::from(ins.serial_idx);
            opt_context.runtime.output_remap_data_set_idx[s] = ins.data_set_idx as u8;
            opt_context.runtime.output_remap_data_type[s] = match ins.op_code {
                EVectorVMOp::outputdata_float | EVectorVMOp::outputdata_float_from_half => 0,
                EVectorVMOp::outputdata_int32 => 1,
                EVectorVMOp::outputdata_half | EVectorVMOp::outputdata_half_from_half => 2,
                _ => 0,
            };
            opt_context.runtime.output_remap_dst[s] = ins.dst_reg_idx;
        }
        opt_context.runtime.num_outputs_remapped = len as u16;
        opt_context.runtime.num_output_instructions = output_regs.len() as u16;
    } else {
        opt_context.runtime.output_remap_data_set_idx.clear();
        opt_context.runtime.output_remap_data_type.clear();
        opt_context.runtime.output_remap_dst.clear();
        opt_context.runtime.num_outputs_remapped = 0;
        opt_context.runtime.num_output_instructions = 0;
    }
}

/// Step 16: Allocate minimized temporary register slots via backward liveness scan.
fn allocate_temp_registers(opt_context: &mut FVectorVMOptimizerContext, num_ssa_regs: u16) {
    let entries = usize::from(num_ssa_regs).max(1);
    let mut reg_to_ssa = vec![0xFFFFu16; entries];
    let mut ssa_to_reg = vec![0xFFFFu16; entries];
    let mut live_count = 0usize;
    let mut max_live = 0usize;

    for i in (0..opt_context.intermediate.instructions.len()).rev() {
        let ins = &opt_context.intermediate.instructions[i];
        if ins.op_cat == EVectorVMOpCategory::Input
            || ins.ins_merged_idx != -1
            || (ins.num_input_registers == 0 && ins.num_output_registers == 0)
        {
            continue;
        }
        let base = usize::from(ins.reg_ptr_offset);
        let num_in = ins.num_input_registers as usize;
        let num_out = ins.num_output_registers as usize;
        let op_code = ins.op_code;

        let mut unread_ssa = [0u16; 2];
        let mut num_unread = 0usize;
        let mut unread_mask = 0u32;
        if op_code == EVectorVMOp::acquire_id {
            for j in 0..num_out {
                let reg_idx = base + num_in + j;
                let ssa_reg = opt_context.intermediate.ssa_register_usage_buffer[reg_idx];
                let rtype = opt_context.intermediate.register_usage_type[reg_idx];
                if rtype == VVM_RT_TEMPREG
                    && ssa_reg != 0xFFFF
                    && ssa_to_reg[usize::from(ssa_reg)] == 0xFFFF
                {
                    unread_mask |= 1u32 << j;
                    opt_context.intermediate.register_usage_buffer[reg_idx] = 0xFFFF;
                    for k in 0..num_ssa_regs {
                        if reg_to_ssa[usize::from(k)] == 0xFFFF {
                            opt_context.intermediate.register_usage_buffer[reg_idx] = k;
                            reg_to_ssa[usize::from(k)] = ssa_reg;
                            ssa_to_reg[usize::from(ssa_reg)] = k;
                            live_count += 1;
                            max_live = max_live.max(usize::from(k) + 1);
                            unread_ssa[num_unread] = ssa_reg;
                            num_unread += 1;
                            break;
                        }
                    }
                }
            }
        }

        let hold_outputs = op_code == EVectorVMOp::external_func_call;
        let mut held_outputs: Vec<u16> = Vec::new();
        for j in 0..num_out {
            if unread_mask & (1u32 << j) != 0 {
                continue;
            }
            let reg_idx = base + num_in + j;
            let ssa_reg = opt_context.intermediate.ssa_register_usage_buffer[reg_idx];
            if opt_context.intermediate.register_usage_type[reg_idx] == VVM_RT_TEMPREG {
                if ssa_reg != 0xFFFF && ssa_to_reg[usize::from(ssa_reg)] != 0xFFFF {
                    let phys = ssa_to_reg[usize::from(ssa_reg)];
                    opt_context.intermediate.register_usage_buffer[reg_idx] = phys;
                    if hold_outputs {
                        held_outputs.push(ssa_reg);
                    } else {
                        live_count -= 1;
                        reg_to_ssa[usize::from(phys)] = 0xFFFF;
                        ssa_to_reg[usize::from(ssa_reg)] = 0xFFFF;
                    }
                } else {
                    opt_context.intermediate.register_usage_buffer[reg_idx] = 0xFFFF;
                }
            }
        }

        for j in 0..num_in {
            let reg_idx = base + j;
            let ssa_reg = opt_context.intermediate.ssa_register_usage_buffer[reg_idx];
            if opt_context.intermediate.register_usage_type[reg_idx] == VVM_RT_TEMPREG {
                if ssa_to_reg[usize::from(ssa_reg)] == 0xFFFF {
                    for k in 0..num_ssa_regs {
                        if reg_to_ssa[usize::from(k)] == 0xFFFF {
                            opt_context.intermediate.register_usage_buffer[reg_idx] = k;
                            reg_to_ssa[usize::from(k)] = ssa_reg;
                            ssa_to_reg[usize::from(ssa_reg)] = k;
                            live_count += 1;
                            max_live = max_live.max(usize::from(k) + 1);
                            break;
                        }
                    }
                } else {
                    opt_context.intermediate.register_usage_buffer[reg_idx] =
                        ssa_to_reg[usize::from(ssa_reg)];
                }
            }
        }

        max_live = max_live.max(live_count);
        for ssa_reg in held_outputs {
            let phys = ssa_to_reg[usize::from(ssa_reg)];
            reg_to_ssa[usize::from(phys)] = 0xFFFF;
            ssa_to_reg[usize::from(ssa_reg)] = 0xFFFF;
            live_count -= 1;
        }
        for &ssa_reg in &unread_ssa[..num_unread] {
            let phys = ssa_to_reg[usize::from(ssa_reg)];
            reg_to_ssa[usize::from(phys)] = 0xFFFF;
            ssa_to_reg[usize::from(ssa_reg)] = 0xFFFF;
            live_count -= 1;
        }
    }

    opt_context.runtime.num_temp_registers = max_live as u32;
}

/// Rewrite all occurrences of `(reg, reg_type)` across `instructions[0..=max_ins_idx]` to `VVM_RT_OUTPUT`.
fn rewrite_temp_to_output(
    opt_context: &mut FVectorVMOptimizerContext,
    max_ins_idx: usize,
    target_reg: u16,
    target_type: u8,
    output_serial: u16,
) {
    for ii in (0..=max_ins_idx).rev() {
        let ins2 = &opt_context.intermediate.instructions[ii];
        let base2 = usize::from(ins2.reg_ptr_offset);
        let total = (ins2.num_input_registers + ins2.num_output_registers) as usize;
        for j in 0..total {
            let idx2 = base2 + j;
            if opt_context.intermediate.register_usage_buffer[idx2] == target_reg
                && opt_context.intermediate.register_usage_type[idx2] == target_type
            {
                opt_context.intermediate.register_usage_buffer[idx2] = output_serial;
                opt_context.intermediate.register_usage_type[idx2] = VVM_RT_OUTPUT;
            }
        }
    }
}

/// Step 17: Alias temporary registers directly into output buffers where safe.
fn alias_temp_to_outputs(opt_context: &mut FVectorVMOptimizerContext) -> Vec<u16> {
    let num_temps = opt_context.runtime.num_temp_registers as usize;
    let num_remapped_out = usize::from(opt_context.runtime.num_outputs_remapped).max(num_temps);
    let mut final_remap: Vec<u16> = (0..num_remapped_out as u16).collect();
    if opt_context.runtime.num_outputs_remapped == 0 {
        return final_remap;
    }

    let mut keep_temp = vec![false; num_temps];
    let mut available_outputs: Vec<u16> = Vec::with_capacity(num_remapped_out);
    for i in (0..opt_context.intermediate.instructions.len()).rev() {
        let ins = &opt_context.intermediate.instructions[i];
        if ins.ins_merged_idx != -1 {
            continue;
        }
        let op_code = ins.op_code;
        let op_cat = ins.op_cat;
        let base = usize::from(ins.reg_ptr_offset);
        let serial_idx = ins.serial_idx;
        let num_regs = (ins.num_input_registers + ins.num_output_registers) as usize;
        if op_code == EVectorVMOp::outputdata_float || op_code == EVectorVMOp::outputdata_int32 {
            let reg_idx = base + 1;
            let reg = opt_context.intermediate.register_usage_buffer[reg_idx];
            let rtype = opt_context.intermediate.register_usage_type[reg_idx];
            if rtype == VVM_RT_TEMPREG {
                if reg != 0xFFFF && !keep_temp[usize::from(reg)] {
                    opt_context.intermediate.register_usage_type[reg_idx] = VVM_RT_OUTPUT;
                    opt_context.intermediate.register_usage_buffer[reg_idx] = serial_idx;
                    if i > 0 {
                        rewrite_temp_to_output(opt_context, i - 1, reg, rtype, serial_idx);
                    }
                }
            } else if !available_outputs.contains(&serial_idx) {
                available_outputs.push(serial_idx);
            }
        } else if op_cat != EVectorVMOpCategory::Input {
            let check_count = if op_code == EVectorVMOp::acquireindex {
                num_regs.saturating_sub(1)
            } else {
                num_regs
            };
            for j in 0..check_count {
                let reg_idx = base + j;
                let reg = opt_context.intermediate.register_usage_buffer[reg_idx];
                let rtype = opt_context.intermediate.register_usage_type[reg_idx];
                if reg != 0xFFFF && rtype == VVM_RT_TEMPREG && !keep_temp[usize::from(reg)] {
                    if let Some(output_idx) = available_outputs.pop() {
                        rewrite_temp_to_output(opt_context, i, reg, rtype, output_idx);
                    } else {
                        keep_temp[usize::from(reg)] = true;
                    }
                }
            }
        }
    }

    let mut kept_count = 0u16;
    for (i, &keep) in keep_temp.iter().enumerate() {
        if keep {
            final_remap[i] = kept_count;
            kept_count += 1;
        }
    }
    opt_context.runtime.num_temp_registers = u32::from(kept_count);
    final_remap
}

/// Encode one intermediate register slot into the final flat VM register index.
fn encode_reg_operand(
    opt_context: &FVectorVMOptimizerContext,
    idx: usize,
    final_temp_remap: &[u16],
) -> u16 {
    let reg = opt_context.intermediate.register_usage_buffer[idx];
    let rtype = opt_context.intermediate.register_usage_type[idx];
    if reg == 0xFFFF || rtype == VVM_RT_INVALID {
        0xFFFF
    } else if rtype == VVM_RT_CONST {
        reg + opt_context.runtime.num_temp_registers as u16
    } else if rtype == VVM_RT_INPUT {
        reg + opt_context.runtime.num_temp_registers as u16
            + opt_context.runtime.num_consts_remapped
    } else if rtype == VVM_RT_OUTPUT {
        reg + opt_context.runtime.num_temp_registers as u16
            + opt_context.runtime.num_consts_remapped
            + opt_context.runtime.num_inputs_remapped * 2
    } else {
        final_temp_remap[usize::from(reg)]
    }
}

/// Step 18: Emit the optimized flat-register bytecode stream.
fn write_optimized_bytecode(
    opt_context: &mut FVectorVMOptimizerContext,
    ext_fn_io_data: &[FVectorVMExtFunctionData],
    final_temp_remap: &[u16],
) {
    let mut out = Vec::new();
    let num_ins = opt_context.intermediate.instructions.len();
    let output_base = opt_context.runtime.num_temp_registers as u16
        + opt_context.runtime.num_consts_remapped
        + opt_context.runtime.num_inputs_remapped * 2;
    let mut i = 0usize;
    while i < num_ins {
        if opt_context.intermediate.instructions[i].ins_merged_idx != -1 {
            i += 1;
            continue;
        }
        let op_offset = out.len() as u32;
        opt_context.intermediate.instructions[i].ptr_offset_in_optimized_bytecode = op_offset;
        let op_code = opt_context.intermediate.instructions[i].op_code;
        if matches!(
            op_code,
            EVectorVMOp::random
                | EVectorVMOp::randomi
                | EVectorVMOp::random_add
                | EVectorVMOp::random_2x
        ) {
            opt_context.runtime.flags |= VVM_FLAG_HAS_RAND_INSTRUCTION;
        }
        let op_cat = opt_context.intermediate.instructions[i].op_cat;
        match op_cat {
            EVectorVMOpCategory::Input => {
                opt_context.intermediate.instructions[i].ptr_offset_in_optimized_bytecode =
                    u32::MAX;
            }
            EVectorVMOpCategory::Output => {
                let first_ds = opt_context.intermediate.instructions[i].data_set_idx;
                let first_idx_ssa = opt_context.intermediate.ssa_register_usage_buffer
                    [usize::from(opt_context.intermediate.instructions[i].reg_ptr_offset)];
                let mut batch = 1usize;
                for next in &opt_context.intermediate.instructions[(i + 1)..] {
                    if next.op_code == op_code
                        && next.data_set_idx == first_ds
                        && opt_context.intermediate.ssa_register_usage_buffer
                            [usize::from(next.reg_ptr_offset)]
                            == first_idx_ssa
                    {
                        batch += 1;
                        if batch >= 0xFF {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                out.push(op_code as u8);
                out.push(batch as u8);
                out.push(first_ds as u8);
                for j in 0..batch {
                    let src_idx =
                        usize::from(opt_context.intermediate.instructions[i + j].reg_ptr_offset)
                            + 1;
                    let reg = encode_reg_operand(opt_context, src_idx, final_temp_remap);
                    out.extend_from_slice(&reg.to_le_bytes());
                }
                for j in 0..batch {
                    let serial = opt_context.intermediate.instructions[i + j].serial_idx;
                    out.extend_from_slice(&(output_base + serial).to_le_bytes());
                }
                i += batch - 1;
            }
            EVectorVMOpCategory::Op => {
                out.push(op_code as u8);
                let base = usize::from(opt_context.intermediate.instructions[i].reg_ptr_offset);
                let total = (opt_context.intermediate.instructions[i].num_input_registers
                    + opt_context.intermediate.instructions[i].num_output_registers)
                    as usize;
                for j in 0..total {
                    let reg = encode_reg_operand(opt_context, base + j, final_temp_remap);
                    out.extend_from_slice(&reg.to_le_bytes());
                }
            }
            EVectorVMOpCategory::IndexGen => {
                out.push(op_code as u8);
                let reg_idx = usize::from(opt_context.intermediate.instructions[i].reg_ptr_offset);
                let reg = encode_reg_operand(opt_context, reg_idx, final_temp_remap);
                out.extend_from_slice(&reg.to_le_bytes());
                out.push(opt_context.intermediate.instructions[i].data_set_idx as u8);
            }
            EVectorVMOpCategory::ExtFnCall => {
                let ext_fn_idx = opt_context.intermediate.instructions[i].ext_fn_idx;
                let base = usize::from(opt_context.intermediate.instructions[i].reg_ptr_offset);
                let entry = &ext_fn_io_data[usize::from(ext_fn_idx)];
                let total = (entry.num_inputs + entry.num_outputs) as usize;
                let mut num_dummies = 0u32;
                out.push(op_code as u8);
                out.extend_from_slice(&ext_fn_idx.to_le_bytes());
                for j in 0..total {
                    if opt_context.intermediate.register_usage_buffer[base + j] == 0xFFFF {
                        num_dummies += 1;
                    }
                    let reg = encode_reg_operand(opt_context, base + j, final_temp_remap);
                    out.extend_from_slice(&reg.to_le_bytes());
                }
                opt_context.runtime.num_dummy_regs_req =
                    opt_context.runtime.num_dummy_regs_req.max(num_dummies);
            }
            EVectorVMOpCategory::Stat => {}
            EVectorVMOpCategory::RWBuffer => {
                out.push(op_code as u8);
                let base = usize::from(opt_context.intermediate.instructions[i].reg_ptr_offset);
                let r0 = encode_reg_operand(opt_context, base, final_temp_remap);
                let r1 = encode_reg_operand(opt_context, base + 1, final_temp_remap);
                out.extend_from_slice(&r0.to_le_bytes());
                out.extend_from_slice(&r1.to_le_bytes());
                out.push(opt_context.intermediate.instructions[i].data_set_idx as u8);
            }
            EVectorVMOpCategory::Other => {
                if op_code == EVectorVMOp::done {
                    out.extend_from_slice(&[op_code as u8; 8]);
                    break;
                }
            }
        }
        i += 1;
    }
    if !out.is_empty() {
        out.push(0);
    }
    opt_context.runtime.num_bytecode_bytes = out.len() as u32;
    opt_context.runtime.output_bytecode = out;
}

/// Optimize compiler-format VectorVM bytecode into flat-register runtime bytecode and tables.
pub fn optimize_vector_vm_script(
    bytecode: &[u8],
    ext_fn_io_data: &[FVectorVMExtFunctionData],
    opt_context: &mut FVectorVMOptimizerContext,
    hash_id: u64,
    flags: u32,
) -> u32 {
    free_optimizer_context(opt_context);
    if bytecode.len() <= 1 {
        return 0;
    }
    opt_context.runtime.optimize_hash_id = hash_id;
    opt_context.runtime.flags = flags;
    opt_context.runtime.max_ext_fn_used = -1;

    if let Err(err_flags) = parse_instructions(opt_context, bytecode, ext_fn_io_data) {
        return set_optimizer_error(opt_context, err_flags, line!());
    }
    if let Err(err_flags) = setup_ext_fns_and_verify(opt_context, ext_fn_io_data) {
        return set_optimizer_error(opt_context, err_flags, line!());
    }

    let mut num_ssa_regs = match compute_ssa_registers(opt_context) {
        Ok(count) => count,
        Err(err_flags) => return set_optimizer_error(opt_context, err_flags, line!()),
    };
    match remove_dead_instructions(opt_context) {
        Ok(removed) if removed > 0 => {
            num_ssa_regs = match compute_ssa_registers(opt_context) {
                Ok(count) => count,
                Err(err_flags) => return set_optimizer_error(opt_context, err_flags, line!()),
            };
        }
        Ok(_) => {}
        Err(err_flags) => return set_optimizer_error(opt_context, err_flags, line!()),
    }

    remove_casts(opt_context);
    let one_past_last_input_idx = remap_direct_inputs(opt_context);
    prune_orphaned_ops(opt_context);

    let num_parent_entries =
        usize::from(num_ssa_regs).max(opt_context.intermediate.num_registers_used as usize);
    let num_parent_aligned = (num_parent_entries + 3) & !3;
    opt_context.intermediate.parent_instruction_idx = vec![0xFFFFu16; num_parent_aligned];
    set_parent_instruction_indices(opt_context);

    reorder_acquire_index(opt_context, one_past_last_input_idx);
    reorder_outputs(opt_context);
    reorder_independent_ops(opt_context);
    group_and_sort_outputs(opt_context);

    let mergable = find_mergable_ops(opt_context);
    apply_merges(opt_context, &mergable);
    build_io_remap_tables(opt_context);
    allocate_temp_registers(opt_context, num_ssa_regs);
    let final_temp_remap = alias_temp_to_outputs(opt_context);
    write_optimized_bytecode(opt_context, ext_fn_io_data, &final_temp_remap);

    if flags & VVM_FLAG_OPT_SAVE_INTERMEDIATE_STATE == 0 {
        opt_context.intermediate = FVectorVMOptimizerIntermediate::default();
    }
    0
}

/// Format a register slice as comma-separated `R`/`C`/`I`/`O` entries.
fn append_register_list(
    out: &mut String,
    context: &FVectorVMOptimizerContext,
    reg_offset: usize,
    count: usize,
) {
    for i in 0..count {
        if i > 0 {
            out.push_str(", ");
        }
        let prefix = match context.intermediate.register_usage_type[reg_offset + i] {
            VVM_RT_TEMPREG => "R",
            VVM_RT_CONST => "C",
            VVM_RT_INPUT => "I",
            VVM_RT_OUTPUT => "O",
            _ => "",
        };
        out.push_str(prefix);
        out.push('[');
        out.push_str(&context.intermediate.register_usage_buffer[reg_offset + i].to_string());
        out.push(']');
    }
}

/// Format one intermediate instruction into UE 6 golden-compatible disassembly.
fn format_instruction_string(
    context: &FVectorVMOptimizerContext,
    instr_idx: usize,
) -> Option<String> {
    let ins = &context.intermediate.instructions[instr_idx];
    if ins.ins_merged_idx != -1 {
        return None;
    }
    let op_name = get_op_name(ins.op_code);
    let reg_off = usize::from(ins.reg_ptr_offset);
    let num_in = ins.num_input_registers as usize;
    let num_out = ins.num_output_registers as usize;
    let mut s = String::new();
    match ins.op_cat {
        EVectorVMOpCategory::Input => {
            append_register_list(&mut s, context, reg_off + num_in, 1);
            s.push_str(" = ");
            s.push_str(op_name);
            s.push_str("()");
        }
        EVectorVMOpCategory::Output => {
            s.push_str(op_name);
            s.push('(');
            s.push_str(&ins.data_set_idx.to_string());
            s.push_str(", ");
            s.push_str(&ins.dst_reg_idx.to_string());
            s.push_str(", ");
            append_register_list(&mut s, context, reg_off, num_in);
            s.push(')');
        }
        EVectorVMOpCategory::Op => {
            append_register_list(&mut s, context, reg_off + num_in, num_out);
            s.push_str(" = ");
            s.push_str(op_name);
            s.push('(');
            append_register_list(&mut s, context, reg_off, num_in);
            s.push(')');
        }
        EVectorVMOpCategory::ExtFnCall => {
            s.push_str(op_name);
            s.push('(');
            append_register_list(&mut s, context, reg_off, num_in);
            if num_in > 0 && num_out > 0 {
                s.push_str(", ");
            }
            append_register_list(&mut s, context, reg_off + num_in, num_out);
            s.push(')');
        }
        EVectorVMOpCategory::IndexGen => {
            append_register_list(&mut s, context, reg_off + num_in, 1);
            s.push_str(" = ");
            s.push_str(op_name);
            s.push('(');
            append_register_list(&mut s, context, reg_off, num_in);
            s.push(')');
        }
        EVectorVMOpCategory::RWBuffer | EVectorVMOpCategory::Stat | EVectorVMOpCategory::Other => {
            s.push_str(op_name);
            s.push('(');
            append_register_list(&mut s, context, reg_off, num_in);
            s.push(')');
        }
    }
    Some(s)
}

/// Generate the human-readable disassembly matching UE 6 golden snapshots.
pub fn generate_human_readable_script(context: &FVectorVMOptimizerContext) -> String {
    let num_ops = context.intermediate.instructions.len();
    let num_consts = context.runtime.num_consts_remapped;
    let mut out = String::new();
    out.push_str("\n-------------------------------\n");
    out.push_str("Summary\n");
    out.push_str("-------------------------------\n");
    out.push_str(&format!("Num Byte Code Ops: {num_ops}\n"));
    out.push_str(&format!("Num Constants: {num_consts}\n"));
    out.push_str("\n-------------------------------\n");
    out.push_str("Constant Table\n");
    out.push_str("-------------------------------\n");
    out.push_str("-------------------------------\n");
    out.push_str(&format!("Byte Code ({num_ops} Ops)\n"));
    out.push_str("-------------------------------\n");
    for op_idx in 0..num_ops {
        if let Some(inst) = format_instruction_string(context, op_idx) {
            out.push_str(&format!("{op_idx}\t| {inst};\n"));
        }
    }
    out.push_str("-------------------------------\n");
    out
}
