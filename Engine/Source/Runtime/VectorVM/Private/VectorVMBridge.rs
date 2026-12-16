use super::optimized_program::FVectorVMOptimizedProgram;
use super::optimizer::FVectorVMOptimizerContext;
use super::types::{FVectorVMExtFunctionData, FVectorVMRuntimeContext};
use super::{EVectorVMOp, EVectorVMOpCategory};
use super::{op_category, op_from_u8, op_num_inputs, op_num_outputs};

/// Serialized runtime-context header matching UE 6 field order and widths.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FRuntimeContextData {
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
    pub hash_id: u64,
}

impl FRuntimeContextData {
    /// Read a header from the leading bytes of context data.
    pub(crate) fn read(bytes: &[u8]) -> Option<Self> {
        let mut offset = 0usize;
        let num_bytecode_bytes = read_u32(bytes, &mut offset)?;
        let max_output_data_set = read_u32(bytes, &mut offset)?;
        let num_consts_alloced = read_u16(bytes, &mut offset)?;
        let num_temp_registers = read_u32(bytes, &mut offset)?;
        let num_consts_remapped = read_u16(bytes, &mut offset)?;
        let num_inputs_remapped = read_u16(bytes, &mut offset)?;
        let num_no_advance_inputs = read_u16(bytes, &mut offset)?;
        let num_input_data_sets = read_u16(bytes, &mut offset)?;
        let num_outputs_remapped = read_u16(bytes, &mut offset)?;
        let num_output_instructions = read_u16(bytes, &mut offset)?;
        let num_ext_fns = read_u32(bytes, &mut offset)?;
        let max_ext_fn_registers = read_u32(bytes, &mut offset)?;
        let num_dummy_regs_req = read_u32(bytes, &mut offset)?;
        let max_ext_fn_used = read_i32(bytes, &mut offset)?;
        let flags = read_u32(bytes, &mut offset)?;
        let hash_id = read_u64(bytes, &mut offset)?;
        Some(Self {
            num_bytecode_bytes,
            max_output_data_set,
            num_consts_alloced,
            num_temp_registers,
            num_consts_remapped,
            num_inputs_remapped,
            num_no_advance_inputs,
            num_input_data_sets,
            num_outputs_remapped,
            num_output_instructions,
            num_ext_fns,
            max_ext_fn_registers,
            num_dummy_regs_req,
            max_ext_fn_used,
            flags,
            hash_id,
        })
    }

    /// Append the serialized header fields in engine order.
    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.num_bytecode_bytes.to_le_bytes());
        out.extend_from_slice(&self.max_output_data_set.to_le_bytes());
        out.extend_from_slice(&self.num_consts_alloced.to_le_bytes());
        out.extend_from_slice(&self.num_temp_registers.to_le_bytes());
        out.extend_from_slice(&self.num_consts_remapped.to_le_bytes());
        out.extend_from_slice(&self.num_inputs_remapped.to_le_bytes());
        out.extend_from_slice(&self.num_no_advance_inputs.to_le_bytes());
        out.extend_from_slice(&self.num_input_data_sets.to_le_bytes());
        out.extend_from_slice(&self.num_outputs_remapped.to_le_bytes());
        out.extend_from_slice(&self.num_output_instructions.to_le_bytes());
        out.extend_from_slice(&self.num_ext_fns.to_le_bytes());
        out.extend_from_slice(&self.max_ext_fn_registers.to_le_bytes());
        out.extend_from_slice(&self.num_dummy_regs_req.to_le_bytes());
        out.extend_from_slice(&self.max_ext_fn_used.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.hash_id.to_le_bytes());
    }
}

/// Computed byte offsets of every table in frozen context data.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FContextInfoLayout {
    pub bytecode_size: u32,
    pub output_remap_data_set_idx_size: u32,
    pub bytecode_offset: usize,
    pub const_remap_offset: usize,
    pub input_remap_offset: usize,
    pub input_data_set_offsets_offset: usize,
    pub output_remap_data_set_idx_offset: usize,
    pub output_remap_data_type_offset: usize,
    pub output_remap_dst_offset: usize,
    pub ext_fn_offset: usize,
    pub total_size: usize,
}

/// Align a byte offset up to the next 16-byte boundary.
fn align16(value: usize) -> usize {
    (value + 15) & !15
}

impl FContextInfoLayout {
    /// Compute every table offset and the total frozen size.
    pub(crate) fn new(header: &FRuntimeContextData) -> Self {
        let property_size = 56u32;
        let bytecode_size = header.num_bytecode_bytes;
        let const_remap_size = u32::from(header.num_consts_remapped) * 2;
        let input_remap_size = u32::from(header.num_inputs_remapped) * 2;
        let input_data_set_offsets_size = u32::from(header.num_input_data_sets) * 16;
        let output_remap_data_set_idx_size = u32::from(header.num_outputs_remapped);
        let output_remap_data_type_size = u32::from(header.num_outputs_remapped) * 2;
        let output_remap_dst_size = u32::from(header.num_outputs_remapped) * 2;
        let ext_fn_size = header.num_ext_fns * 16;
        let bytecode_offset = align16(property_size as usize);
        let const_remap_offset = align16(bytecode_offset + bytecode_size as usize);
        let input_remap_offset = align16(const_remap_offset + const_remap_size as usize);
        let input_data_set_offsets_offset = align16(input_remap_offset + input_remap_size as usize);
        let output_remap_data_set_idx_offset =
            align16(input_data_set_offsets_offset + input_data_set_offsets_size as usize);
        let output_remap_data_type_offset =
            align16(output_remap_data_set_idx_offset + output_remap_data_set_idx_size as usize);
        let output_remap_dst_offset =
            align16(output_remap_data_type_offset + output_remap_data_type_size as usize);
        let ext_fn_offset = align16(output_remap_dst_offset + output_remap_dst_size as usize);
        let total_size = align16(ext_fn_offset + ext_fn_size as usize);
        Self {
            bytecode_size,
            output_remap_data_set_idx_size,
            bytecode_offset,
            const_remap_offset,
            input_remap_offset,
            input_data_set_offsets_offset,
            output_remap_data_set_idx_offset,
            output_remap_data_type_offset,
            output_remap_dst_offset,
            ext_fn_offset,
            total_size,
        }
    }
}

/// Source tables needed to serialize frozen context data.
struct FContextTables<'a> {
    bytecode: &'a [u8],
    const_remap: &'a [u16],
    input_remap_table: &'a [u16],
    input_data_set_offsets: &'a [u16],
    output_remap_data_set_idx: &'a [u8],
    output_remap_data_type: &'a [u16],
    output_remap_dst: &'a [u16],
    ext_fn_table: &'a [FVectorVMExtFunctionData],
}

/// Read one little-endian 16-bit value and advance the cursor.
fn read_u16(bytes: &[u8], offset: &mut usize) -> Option<u16> {
    let start = *offset;
    let slice = bytes.get(start..start + 2)?;
    *offset += 2;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

/// Read one little-endian 32-bit value and advance the cursor.
fn read_u32(bytes: &[u8], offset: &mut usize) -> Option<u32> {
    let start = *offset;
    let slice = bytes.get(start..start + 4)?;
    *offset += 4;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Read one little-endian signed 32-bit value and advance the cursor.
fn read_i32(bytes: &[u8], offset: &mut usize) -> Option<i32> {
    read_u32(bytes, offset).map(|value| value as i32)
}

/// Read one little-endian 64-bit value and advance the cursor.
fn read_u64(bytes: &[u8], offset: &mut usize) -> Option<u64> {
    let start = *offset;
    let slice = bytes.get(start..start + 8)?;
    *offset += 8;
    Some(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

/// Read a little-endian u16 table from a byte range.
fn read_u16_table(bytes: &[u8], offset: usize, count: usize) -> Vec<u16> {
    let mut table = Vec::with_capacity(count);
    for index in 0..count {
        let start = offset + index * 2;
        let slice = &bytes[start..start + 2];
        table.push(u16::from_le_bytes([slice[0], slice[1]]));
    }
    table
}

/// Write a u16 table in little-endian order.
fn write_u16_table(target: &mut [u8], offset: usize, source: &[u16]) {
    for (index, value) in source.iter().enumerate() {
        let start = offset + index * 2;
        target[start..start + 2].copy_from_slice(&value.to_le_bytes());
    }
}

/// Serialize header and tables into one aligned frozen context block.
fn write_context_data(header: &FRuntimeContextData, tables: &FContextTables<'_>) -> Vec<u8> {
    let layout = FContextInfoLayout::new(header);
    let mut buffer = vec![0u8; layout.total_size];
    let mut serialized = Vec::new();
    header.write(&mut serialized);
    buffer[..serialized.len()].copy_from_slice(&serialized);
    buffer[layout.bytecode_offset..layout.bytecode_offset + layout.bytecode_size as usize]
        .copy_from_slice(tables.bytecode);
    write_u16_table(&mut buffer, layout.const_remap_offset, tables.const_remap);
    write_u16_table(
        &mut buffer,
        layout.input_remap_offset,
        tables.input_remap_table,
    );
    write_u16_table(
        &mut buffer,
        layout.input_data_set_offsets_offset,
        tables.input_data_set_offsets,
    );
    buffer[layout.output_remap_data_set_idx_offset
        ..layout.output_remap_data_set_idx_offset + layout.output_remap_data_set_idx_size as usize]
        .copy_from_slice(tables.output_remap_data_set_idx);
    write_u16_table(
        &mut buffer,
        layout.output_remap_data_type_offset,
        tables.output_remap_data_type,
    );
    write_u16_table(
        &mut buffer,
        layout.output_remap_dst_offset,
        tables.output_remap_dst,
    );
    for (index, entry) in tables.ext_fn_table.iter().enumerate() {
        let start = layout.ext_fn_offset + index * 16;
        buffer[start + 8..start + 12].copy_from_slice(&entry.num_inputs.to_le_bytes());
        buffer[start + 12..start + 16].copy_from_slice(&entry.num_outputs.to_le_bytes());
    }
    buffer
}

/// Freeze an optimizer context into verified runtime context data.
pub fn freeze_optimizer_context(context: &FVectorVMOptimizerContext) -> Result<Vec<u8>, String> {
    let rt = &context.runtime;
    let header = FRuntimeContextData {
        num_bytecode_bytes: rt.num_bytecode_bytes,
        max_output_data_set: rt.max_output_data_set,
        num_consts_alloced: rt.num_consts_alloced,
        num_temp_registers: rt.num_temp_registers,
        num_consts_remapped: rt.num_consts_remapped,
        num_inputs_remapped: rt.num_inputs_remapped,
        num_no_advance_inputs: rt.num_no_advance_inputs,
        num_input_data_sets: rt.num_input_data_sets,
        num_outputs_remapped: rt.num_outputs_remapped,
        num_output_instructions: rt.num_output_instructions,
        num_ext_fns: rt.num_ext_fns,
        max_ext_fn_registers: rt.max_ext_fn_registers,
        num_dummy_regs_req: rt.num_dummy_regs_req,
        max_ext_fn_used: rt.max_ext_fn_used,
        flags: rt.flags,
        hash_id: rt.optimize_hash_id,
    };
    let tables = FContextTables {
        bytecode: &rt.output_bytecode[..rt.num_bytecode_bytes as usize],
        const_remap: &rt.const_remap[..usize::from(rt.num_consts_remapped)],
        input_remap_table: &rt.input_remap_table[..usize::from(rt.num_inputs_remapped)],
        input_data_set_offsets: &rt.input_data_set_offsets
            [..usize::from(rt.num_input_data_sets) * 8],
        output_remap_data_set_idx: &rt.output_remap_data_set_idx
            [..usize::from(rt.num_outputs_remapped)],
        output_remap_data_type: &rt.output_remap_data_type[..usize::from(rt.num_outputs_remapped)],
        output_remap_dst: &rt.output_remap_dst[..usize::from(rt.num_outputs_remapped)],
        ext_fn_table: &rt.ext_fn_table[..rt.num_ext_fns as usize],
    };
    let context_data = write_context_data(&header, &tables);
    verify_context_data(&context_data)?;
    Ok(context_data)
}

/// Freeze an optimized program and its external-function signature table.
pub fn freeze_optimized_program(
    program: &FVectorVMOptimizedProgram,
    ext_fn_table: &[FVectorVMExtFunctionData],
    hash_id: u64,
) -> Result<Vec<u8>, String> {
    if program.is_empty() {
        return Err("the program has no bytecode".into());
    }
    if ext_fn_table.len() != program.ext_fn_num_inputs.len()
        || ext_fn_table.len() != program.ext_fn_num_outputs.len()
    {
        return Err(format!(
            "the program was built for {} external functions, the caller passed {}",
            program.ext_fn_num_inputs.len(),
            ext_fn_table.len()
        ));
    }
    for (index, entry) in ext_fn_table.iter().enumerate() {
        if entry.num_inputs != program.ext_fn_num_inputs[index]
            || entry.num_outputs != program.ext_fn_num_outputs[index]
        {
            return Err(format!(
                "external function {index} has {} inputs and {} outputs, the program was built for {} and {}",
                entry.num_inputs,
                entry.num_outputs,
                program.ext_fn_num_inputs[index],
                program.ext_fn_num_outputs[index]
            ));
        }
    }
    let num_outputs_remapped = program.output_remap_dst.len();
    if !program.input_data_set_offsets.len().is_multiple_of(8)
        || program.output_remap_data_set_idx.len() != num_outputs_remapped
        || program.output_remap_data_type.len() != num_outputs_remapped
    {
        return Err("the program's table sizes are inconsistent".into());
    }
    if program.const_remap.len() > 0xFFFF
        || program.input_remap_table.len() > 0xFFFF
        || program.input_data_set_offsets.len() / 8 > 0xFFFF
        || num_outputs_remapped > 0xFFFF
    {
        return Err("the program's tables exceed the 16-bit counts of the context data".into());
    }
    let header = FRuntimeContextData {
        num_bytecode_bytes: program.bytecode.len() as u32,
        max_output_data_set: program.max_output_data_set,
        num_consts_alloced: program.num_consts_alloced,
        num_temp_registers: program.num_temp_registers,
        num_consts_remapped: program.const_remap.len() as u16,
        num_inputs_remapped: program.input_remap_table.len() as u16,
        num_no_advance_inputs: program.num_no_advance_inputs,
        num_input_data_sets: (program.input_data_set_offsets.len() / 8) as u16,
        num_outputs_remapped: num_outputs_remapped as u16,
        num_output_instructions: program.num_output_instructions,
        num_ext_fns: ext_fn_table.len() as u32,
        max_ext_fn_registers: program.max_ext_fn_registers,
        num_dummy_regs_req: program.num_dummy_regs_req,
        max_ext_fn_used: program.max_ext_fn_used,
        flags: program.flags,
        hash_id,
    };
    let tables = FContextTables {
        bytecode: &program.bytecode,
        const_remap: &program.const_remap,
        input_remap_table: &program.input_remap_table,
        input_data_set_offsets: &program.input_data_set_offsets,
        output_remap_data_set_idx: &program.output_remap_data_set_idx,
        output_remap_data_type: &program.output_remap_data_type,
        output_remap_dst: &program.output_remap_dst,
        ext_fn_table,
    };
    let context_data = write_context_data(&header, &tables);
    if let Err(error) = verify_context_data(&context_data) {
        return Err(format!("the frozen program fails verification: {error}"));
    }
    Ok(context_data)
}

/// Thaw frozen context data into runtime tables and counts.
pub fn thaw_runtime_context(
    context_data: &[u8],
    context: &mut FVectorVMRuntimeContext,
) -> Result<(), String> {
    let header = FRuntimeContextData::read(context_data)
        .ok_or_else(|| "the context data is shorter than its header".to_string())?;
    let layout = FContextInfoLayout::new(&header);
    if layout.total_size > context_data.len() {
        return Err(format!(
            "the tables need {} bytes, the context data has {}",
            layout.total_size,
            context_data.len()
        ));
    }
    let output_bytecode = context_data
        [layout.bytecode_offset..layout.bytecode_offset + header.num_bytecode_bytes as usize]
        .to_vec();
    let const_remap = read_u16_table(
        context_data,
        layout.const_remap_offset,
        header.num_consts_remapped as usize,
    );
    let input_remap_table = read_u16_table(
        context_data,
        layout.input_remap_offset,
        header.num_inputs_remapped as usize,
    );
    let input_data_set_offsets = read_u16_table(
        context_data,
        layout.input_data_set_offsets_offset,
        header.num_input_data_sets as usize * 8,
    );
    let output_remap_data_set_idx = context_data[layout.output_remap_data_set_idx_offset
        ..layout.output_remap_data_set_idx_offset + header.num_outputs_remapped as usize]
        .to_vec();
    let output_remap_data_type = read_u16_table(
        context_data,
        layout.output_remap_data_type_offset,
        header.num_outputs_remapped as usize,
    );
    let output_remap_dst = read_u16_table(
        context_data,
        layout.output_remap_dst_offset,
        header.num_outputs_remapped as usize,
    );
    let mut ext_fn_table = Vec::with_capacity(header.num_ext_fns as usize);
    for index in 0..header.num_ext_fns as usize {
        let start = layout.ext_fn_offset + index * 16;
        let num_inputs = i32::from_le_bytes([
            context_data[start + 8],
            context_data[start + 9],
            context_data[start + 10],
            context_data[start + 11],
        ]);
        let num_outputs = i32::from_le_bytes([
            context_data[start + 12],
            context_data[start + 13],
            context_data[start + 14],
            context_data[start + 15],
        ]);
        ext_fn_table.push(FVectorVMExtFunctionData {
            function: None,
            num_inputs,
            num_outputs,
        });
    }
    *context = FVectorVMRuntimeContext {
        output_bytecode,
        const_remap,
        input_remap_table,
        input_data_set_offsets,
        output_remap_data_set_idx,
        output_remap_data_type,
        output_remap_dst,
        ext_fn_table,
        num_bytecode_bytes: header.num_bytecode_bytes,
        max_output_data_set: header.max_output_data_set,
        num_consts_alloced: header.num_consts_alloced,
        num_temp_registers: header.num_temp_registers,
        num_consts_remapped: header.num_consts_remapped,
        num_inputs_remapped: header.num_inputs_remapped,
        num_no_advance_inputs: header.num_no_advance_inputs,
        num_input_data_sets: header.num_input_data_sets,
        num_outputs_remapped: header.num_outputs_remapped,
        num_output_instructions: header.num_output_instructions,
        num_ext_fns: header.num_ext_fns,
        max_ext_fn_registers: header.max_ext_fn_registers,
        num_dummy_regs_req: header.num_dummy_regs_req,
        max_ext_fn_used: header.max_ext_fn_used,
        flags: header.flags,
        optimize_hash_id: header.hash_id,
    };
    Ok(())
}

/// Return operand counts for ops whose counts are fixed by the verifier.
fn get_op_operand_counts(op: EVectorVMOp) -> Option<(i32, i32)> {
    match op {
        EVectorVMOp::exec_index | EVectorVMOp::exec_indexf => Some((0, 1)),
        EVectorVMOp::fasi | EVectorVMOp::iasf => None,
        _ => {
            let inputs = op_num_inputs(op);
            let outputs = op_num_outputs(op);
            if inputs + outputs > 0 {
                Some((inputs, outputs))
            } else {
                None
            }
        }
    }
}

/// Verify that frozen context data can be decoded and executed without out-of-bounds access.
pub fn verify_context_data(context_data: &[u8]) -> Result<(), String> {
    const MAX_TABLE_ENTRIES: usize = 0x10000;
    if context_data.is_empty() {
        return Err("no context data".into());
    }
    let header = FRuntimeContextData::read(context_data)
        .ok_or_else(|| "the context data is shorter than its header".to_string())?;
    if usize::from(header.num_consts_remapped) > MAX_TABLE_ENTRIES
        || usize::from(header.num_inputs_remapped) > MAX_TABLE_ENTRIES
        || usize::from(header.num_input_data_sets) > MAX_TABLE_ENTRIES
        || usize::from(header.num_outputs_remapped) > MAX_TABLE_ENTRIES
        || header.num_ext_fns as usize > MAX_TABLE_ENTRIES
        || header.max_ext_fn_registers as usize > MAX_TABLE_ENTRIES
    {
        return Err("a table count is larger than 16-bit registers can address".into());
    }
    if header.num_temp_registers as usize > MAX_TABLE_ENTRIES {
        return Err(format!(
            "{} temp registers, more than 16-bit registers can address",
            header.num_temp_registers
        ));
    }
    if header.num_dummy_regs_req > header.max_ext_fn_registers {
        return Err(format!(
            "{} dummy registers but external function calls have at most {} operands",
            header.num_dummy_regs_req, header.max_ext_fn_registers
        ));
    }
    let layout = FContextInfoLayout::new(&header);
    if layout.total_size > context_data.len() {
        return Err(format!(
            "the tables need {} bytes, the context data has {}",
            layout.total_size,
            context_data.len()
        ));
    }
    let buffer = context_data;
    let bytecode =
        &buffer[layout.bytecode_offset..layout.bytecode_offset + layout.bytecode_size as usize];
    if header.num_bytecode_bytes == 0 {
        return Err("the program has no bytecode".into());
    }
    if header.max_ext_fn_used < -1 || header.max_ext_fn_used >= MAX_TABLE_ENTRIES as i32 {
        return Err(format!(
            "the highest external function used is {}",
            header.max_ext_fn_used
        ));
    }
    let ext_num_inputs = |index: usize| -> i32 {
        let start = layout.ext_fn_offset + index * 16 + 8;
        i32::from_le_bytes([
            buffer[start],
            buffer[start + 1],
            buffer[start + 2],
            buffer[start + 3],
        ])
    };
    let ext_num_outputs = |index: usize| -> i32 {
        let start = layout.ext_fn_offset + index * 16 + 12;
        i32::from_le_bytes([
            buffer[start],
            buffer[start + 1],
            buffer[start + 2],
            buffer[start + 3],
        ])
    };
    for fn_index in 0..header.num_ext_fns as usize {
        if ext_num_inputs(fn_index) < 0 || ext_num_outputs(fn_index) < 0 {
            return Err(format!(
                "external function {fn_index} has a negative operand count"
            ));
        }
    }
    if header.max_output_data_set > 0xFF {
        return Err(format!(
            "{} output data sets do not fit the one-byte data set index",
            header.max_output_data_set
        ));
    }
    if header.num_output_instructions > header.num_outputs_remapped {
        return Err(format!(
            "{} output buffers but only {} output remap entries",
            header.num_output_instructions, header.num_outputs_remapped
        ));
    }
    let output_remap_data_set_idx = &buffer[layout.output_remap_data_set_idx_offset
        ..layout.output_remap_data_set_idx_offset + header.num_outputs_remapped as usize];
    let output_remap_data_type = read_u16_table(
        buffer,
        layout.output_remap_data_type_offset,
        header.num_outputs_remapped as usize,
    );
    let output_remap_dst = read_u16_table(
        buffer,
        layout.output_remap_dst_offset,
        header.num_outputs_remapped as usize,
    );
    for output_index in 0..header.num_output_instructions as usize {
        if output_remap_data_type[output_index] > 2 {
            return Err(format!(
                "output {output_index} has data type {}",
                output_remap_data_type[output_index]
            ));
        }
        if output_remap_data_set_idx[output_index] as u32 >= header.max_output_data_set {
            return Err(format!(
                "output {output_index} writes data set {}, but there are {} output data sets",
                output_remap_data_set_idx[output_index], header.max_output_data_set
            ));
        }
    }
    if header.num_consts_remapped > header.num_consts_alloced {
        return Err(format!(
            "{} constants remapped but only {} allocated",
            header.num_consts_remapped, header.num_consts_alloced
        ));
    }
    let const_remap_table = read_u16_table(
        buffer,
        layout.const_remap_offset,
        header.num_consts_remapped as usize,
    );
    for (const_index, remapped) in const_remap_table.iter().enumerate() {
        if *remapped >= header.num_consts_alloced {
            return Err(format!(
                "constant {const_index} reads constant table entry {remapped}, but {} are allocated",
                header.num_consts_alloced
            ));
        }
    }
    if header.num_input_data_sets > 0x100 {
        return Err(format!(
            "{} input data sets do not fit the one-byte data set index",
            header.num_input_data_sets
        ));
    }
    let input_remap_table = read_u16_table(
        buffer,
        layout.input_remap_offset,
        header.num_inputs_remapped as usize,
    );
    let input_data_set_offsets = read_u16_table(
        buffer,
        layout.input_data_set_offsets_offset,
        header.num_input_data_sets as usize * 8,
    );
    let mut half_inputs = vec![false; header.num_inputs_remapped as usize];
    let mut no_advance_inputs = vec![false; header.num_inputs_remapped as usize];
    let mut expected = 0usize;
    let mut num_no_advance = 0usize;
    for data_set_index in 0..header.num_input_data_sets as usize {
        let offsets = &input_data_set_offsets[data_set_index * 8..data_set_index * 8 + 8];
        if offsets[0] as usize != expected {
            return Err(format!(
                "input data set {data_set_index} starts at remap entry {}, expected {expected}",
                offsets[0]
            ));
        }
        for type_index in 0..6 {
            if offsets[type_index + 1] < offsets[type_index] {
                return Err(format!(
                    "input data set {data_set_index} has decreasing offsets"
                ));
            }
        }
        if offsets[7] != offsets[6].saturating_sub(offsets[3]) {
            return Err(format!(
                "input data set {data_set_index} counts {} no-advance inputs, its offsets give {}",
                offsets[7],
                offsets[6].saturating_sub(offsets[3])
            ));
        }
        if offsets[6] as usize > header.num_inputs_remapped as usize {
            return Err(format!(
                "input data set {data_set_index} ends at remap entry {}, there are {}",
                offsets[6], header.num_inputs_remapped
            ));
        }
        let half_start = (offsets[2] as usize).min(half_inputs.len());
        let half_end = (offsets[3] as usize).min(half_inputs.len());
        if half_start < half_end {
            half_inputs[half_start..half_end].fill(true);
        }
        let advance_start = (offsets[3] as usize).min(no_advance_inputs.len());
        let advance_end = (offsets[6] as usize).min(no_advance_inputs.len());
        if advance_start < advance_end {
            no_advance_inputs[advance_start..advance_end].fill(true);
        }
        expected = offsets[6] as usize;
        num_no_advance += offsets[7] as usize;
    }
    if expected != header.num_inputs_remapped as usize {
        return Err(format!(
            "the input data sets cover {expected} remap entries, there are {}",
            header.num_inputs_remapped
        ));
    }
    if num_no_advance > header.num_no_advance_inputs as usize {
        return Err(format!(
            "{num_no_advance} no-advance inputs but room for {}",
            header.num_no_advance_inputs
        ));
    }
    for (input_index, remapped) in input_remap_table.iter().enumerate() {
        if *remapped >= 0x4000 {
            return Err(format!(
                "input {input_index} reads register {remapped}, which collides with the input flag bits"
            ));
        }
    }

    let num_temps = header.num_temp_registers;
    let input_end =
        num_temps + u32::from(header.num_consts_remapped) + u32::from(header.num_inputs_remapped);
    let output_base = input_end + u32::from(header.num_inputs_remapped);
    let num_registers = output_base + u32::from(header.num_output_instructions);
    let input_base = num_temps + u32::from(header.num_consts_remapped);
    let is_output = |reg: u32| -> bool {
        reg >= output_base
            && reg < num_registers
            && output_remap_dst[(reg - output_base) as usize] != 0xFFFF
    };
    let is_half_output = |reg: u32| -> bool {
        reg >= output_base
            && reg < num_registers
            && output_remap_data_type[(reg - output_base) as usize] == 2
    };
    let is_writable =
        |reg: u32| -> bool { reg < num_temps || (is_output(reg) && !is_half_output(reg)) };
    let is_readable = |reg: u32| -> bool { reg < input_end || is_writable(reg) };
    let is_readable32 = |reg: u32| -> bool {
        is_readable(reg)
            && !(reg >= input_base && reg < input_end && half_inputs[(reg - input_base) as usize])
    };
    let holds_value_per_instance = |reg: u32| -> bool {
        if reg >= input_base && reg < input_end {
            !no_advance_inputs[(reg - input_base) as usize]
        } else {
            reg < num_temps || is_output(reg)
        }
    };
    let num_bytes = header.num_bytecode_bytes as usize;
    let mut acquired_data_sets = vec![false; header.max_output_data_set as usize];
    let mut pos = 0usize;
    loop {
        if pos >= num_bytes {
            return Err("the bytecode ends without a done op".into());
        }
        let op_pos = pos;
        let op_byte = bytecode[pos];
        let op = op_from_u8(op_byte)
            .ok_or_else(|| format!("byte {op_pos}: unknown opcode {op_byte}"))?;
        let need =
            |num_operand_bytes: usize| -> bool { op_pos + 1 + num_operand_bytes <= num_bytes };
        let read_operand = |operand_index: usize| -> u16 {
            let start = op_pos + 1 + operand_index * 2;
            u16::from_le_bytes([bytecode[start], bytecode[start + 1]])
        };
        let bad_register = |operand_index: usize, reg: u16, what: &str| -> String {
            format!(
                "byte {op_pos}: opcode {op_byte} operand {operand_index} is register {reg}, which is not {what} ({num_registers} registers)"
            )
        };
        match op_category(op) {
            EVectorVMOpCategory::Other => {
                if op != EVectorVMOp::done {
                    return Err(format!(
                        "byte {op_pos}: opcode {op_byte} is never written to optimized bytecode"
                    ));
                }
                if op_pos + 8 > num_bytes {
                    return Err(format!(
                        "byte {op_pos}: the final done op is not followed by seven more bytes"
                    ));
                }
                return Ok(());
            }
            EVectorVMOpCategory::Op => {
                let Some((num_inputs, num_outputs)) = get_op_operand_counts(op) else {
                    return Err(format!(
                        "byte {op_pos}: opcode {op_byte} is never written to optimized bytecode"
                    ));
                };
                let num_operands = (num_inputs + num_outputs) as usize;
                if !need(2 * num_operands) {
                    return Err(format!(
                        "byte {op_pos}: opcode {op_byte} runs past the end of the bytecode"
                    ));
                }
                for operand_index in 0..num_operands {
                    let reg = u32::from(read_operand(operand_index));
                    if operand_index < num_inputs as usize {
                        let readable = if op == EVectorVMOp::half_to_float {
                            is_readable(reg)
                        } else {
                            is_readable32(reg)
                        };
                        if !readable {
                            return Err(bad_register(
                                operand_index,
                                reg as u16,
                                if op == EVectorVMOp::half_to_float {
                                    "readable"
                                } else {
                                    "readable as 32-bit values"
                                },
                            ));
                        }
                    } else if !is_writable(reg) {
                        return Err(bad_register(
                            operand_index,
                            reg as u16,
                            "a temp or output register",
                        ));
                    }
                }
                pos = op_pos + 1 + 2 * num_operands;
            }
            EVectorVMOpCategory::Output => {
                if !need(2) {
                    return Err(format!(
                        "byte {op_pos}: opcode {op_byte} runs past the end of the bytecode"
                    ));
                }
                let num_outputs = bytecode[op_pos + 1] as usize;
                let data_set_idx = bytecode[op_pos + 2] as u32;
                if num_outputs == 0 {
                    return Err(format!("byte {op_pos}: output op with no outputs"));
                }
                if data_set_idx >= header.max_output_data_set {
                    return Err(format!(
                        "byte {op_pos}: output op writes data set {data_set_idx}, but there are {} output data sets",
                        header.max_output_data_set
                    ));
                }
                if !acquired_data_sets[data_set_idx as usize] {
                    return Err(format!(
                        "byte {op_pos}: output op for data set {data_set_idx} before any acquireindex of it"
                    ));
                }
                if !need(2 + 4 * num_outputs) {
                    return Err(format!(
                        "byte {op_pos}: opcode {op_byte} runs past the end of the bytecode"
                    ));
                }
                let reads_halves = matches!(
                    op,
                    EVectorVMOp::outputdata_float_from_half
                        | EVectorVMOp::outputdata_half_from_half
                );
                let dst_data_type = match op {
                    EVectorVMOp::outputdata_int32 => 1u16,
                    EVectorVMOp::outputdata_half | EVectorVMOp::outputdata_half_from_half => 2,
                    _ => 0,
                };
                for output_index in 0..num_outputs {
                    let src_start = op_pos + 3 + output_index * 2;
                    let dst_start = op_pos + 3 + (num_outputs + output_index) * 2;
                    let src = u32::from(u16::from_le_bytes([
                        bytecode[src_start],
                        bytecode[src_start + 1],
                    ]));
                    let dst = u32::from(u16::from_le_bytes([
                        bytecode[dst_start],
                        bytecode[dst_start + 1],
                    ]));
                    let readable = if reads_halves {
                        is_readable(src)
                    } else {
                        is_readable32(src)
                    };
                    if !readable {
                        return Err(bad_register(
                            output_index,
                            src as u16,
                            if reads_halves {
                                "readable"
                            } else {
                                "readable as 32-bit values"
                            },
                        ));
                    }
                    if reads_halves && !holds_value_per_instance(src) {
                        return Err(bad_register(
                            output_index,
                            src as u16,
                            "a register with a value per instance",
                        ));
                    }
                    if !is_output(dst)
                        || output_remap_data_type[(dst - output_base) as usize] != dst_data_type
                    {
                        return Err(bad_register(
                            num_outputs + output_index,
                            dst as u16,
                            if dst_data_type == 2 {
                                "a half output register"
                            } else if dst_data_type == 1 {
                                "an int output register"
                            } else {
                                "a float output register"
                            },
                        ));
                    }
                }
                pos = op_pos + 3 + 4 * num_outputs;
            }
            EVectorVMOpCategory::IndexGen => {
                if !need(3) {
                    return Err(format!(
                        "byte {op_pos}: opcode {op_byte} runs past the end of the bytecode"
                    ));
                }
                let reg = read_operand(0);
                let data_set_idx = bytecode[op_pos + 3] as u32;
                if !is_readable32(u32::from(reg)) {
                    return Err(bad_register(0, reg, "readable as 32-bit values"));
                }
                if data_set_idx >= header.max_output_data_set {
                    return Err(format!(
                        "byte {op_pos}: acquireindex for data set {data_set_idx}, but there are {} output data sets",
                        header.max_output_data_set
                    ));
                }
                acquired_data_sets[data_set_idx as usize] = true;
                pos = op_pos + 4;
            }
            EVectorVMOpCategory::ExtFnCall => {
                if !need(2) {
                    return Err(format!(
                        "byte {op_pos}: opcode {op_byte} runs past the end of the bytecode"
                    ));
                }
                let fn_idx = u32::from(read_operand(0));
                if fn_idx >= header.num_ext_fns {
                    return Err(format!(
                        "byte {op_pos}: calls external function {fn_idx} of {}",
                        header.num_ext_fns
                    ));
                }
                let num_inputs = ext_num_inputs(fn_idx as usize) as u32;
                let num_outputs = ext_num_outputs(fn_idx as usize) as u32;
                let total_operands = u64::from(num_inputs) + u64::from(num_outputs);
                if total_operands > u64::from(header.max_ext_fn_registers) {
                    return Err(format!(
                        "byte {op_pos}: external function {fn_idx} has {total_operands} operands, the decode buffer holds {}",
                        header.max_ext_fn_registers
                    ));
                }
                let num_operands = total_operands as usize;
                if !need(2 + 2 * num_operands) {
                    return Err(format!(
                        "byte {op_pos}: opcode {op_byte} runs past the end of the bytecode"
                    ));
                }
                let mut num_dummies = 0u32;
                for operand_index in 0..num_operands {
                    let start = op_pos + 3 + operand_index * 2;
                    let reg = u16::from_le_bytes([bytecode[start], bytecode[start + 1]]);
                    if reg == 0xFFFF {
                        num_dummies += 1;
                    } else if operand_index < num_inputs as usize {
                        if !is_readable32(u32::from(reg)) {
                            return Err(bad_register(
                                operand_index,
                                reg,
                                "readable as 32-bit values",
                            ));
                        }
                    } else if !is_writable(u32::from(reg)) {
                        return Err(bad_register(
                            operand_index,
                            reg,
                            "a temp or output register",
                        ));
                    }
                }
                if num_dummies > header.num_dummy_regs_req {
                    return Err(format!(
                        "byte {op_pos}: {num_dummies} unused external function operands, room for {}",
                        header.num_dummy_regs_req
                    ));
                }
                pos = op_pos + 3 + 2 * num_operands;
            }
            EVectorVMOpCategory::RWBuffer => {
                if !need(5) {
                    return Err(format!(
                        "byte {op_pos}: opcode {op_byte} runs past the end of the bytecode"
                    ));
                }
                let reg0 = u32::from(read_operand(0));
                let reg1 = u32::from(read_operand(1));
                let data_set_idx = bytecode[op_pos + 5] as u32;
                if op == EVectorVMOp::update_id {
                    if !is_readable32(reg0) || !holds_value_per_instance(reg0) {
                        return Err(bad_register(
                            0,
                            reg0 as u16,
                            "readable as 32-bit values with a value per instance",
                        ));
                    }
                    if !is_readable32(reg1) {
                        return Err(bad_register(1, reg1 as u16, "readable as 32-bit values"));
                    }
                    if data_set_idx >= header.max_output_data_set {
                        return Err(format!(
                            "byte {op_pos}: update_id for data set {data_set_idx}, but there are {} output data sets",
                            header.max_output_data_set
                        ));
                    }
                    if !acquired_data_sets[data_set_idx as usize] {
                        return Err(format!(
                            "byte {op_pos}: update_id for data set {data_set_idx} before any acquireindex of it"
                        ));
                    }
                } else {
                    if !is_writable(reg0) {
                        return Err(bad_register(0, reg0 as u16, "a temp or output register"));
                    }
                    if !is_writable(reg1) {
                        return Err(bad_register(1, reg1 as u16, "a temp or output register"));
                    }
                }
                pos = op_pos + 6;
            }
            _ => {
                return Err(format!(
                    "byte {op_pos}: opcode {op_byte} is never written to optimized bytecode"
                ));
            }
        }
    }
}
