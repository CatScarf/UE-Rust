use niagara::compiled_data::{ENiagaraSimTarget, FNiagaraDataSetCompiledData};
use niagara::dataset::FNiagaraDataSet;
use niagara::script_execution::{
    ENiagaraSystemSimulationScript, FNiagaraScriptExecutionContext,
    FScriptExecutionConstantBufferTable,
};
use niagara::vector_vm;
use niagara::vector_vm::bridge;
use niagara::vector_vm::optimized_program::FVectorVMOptimizedProgram;
use niagara::vector_vm::runtime::{self, EContextDataVerification};
use niagara::vector_vm::types::{
    FVectorVMExecContext, FVectorVMExecInternal, FVectorVMExtFunctionData,
};
use std::sync::Arc;

const KEEP_ALL: u32 = 0x8000_0000;

#[derive(Clone, Copy, Default)]
struct FProgramShape {
    num_temps: usize,
    input_floats: usize,
    input_ints: usize,
    input_halves: usize,
    output_floats: usize,
    output_ints: usize,
    output_halves: usize,
}

struct FProgramBuilder {
    num_temps: usize,
    constants: Vec<u32>,
    input_floats: usize,
    input_ints: usize,
    input_halves: usize,
    output_floats: usize,
    output_ints: usize,
    output_halves: usize,
    flags: u32,
    bytecode: Vec<u8>,
}

impl FProgramBuilder {
    /// Create a builder with built-in keep-all and optional additional constants.
    fn new(shape: FProgramShape, extra_constants: &[u32], flags: u32) -> Self {
        let mut constants = vec![KEEP_ALL];
        constants.extend_from_slice(extra_constants);
        Self {
            num_temps: shape.num_temps,
            constants,
            input_floats: shape.input_floats,
            input_ints: shape.input_ints,
            input_halves: shape.input_halves,
            output_floats: shape.output_floats,
            output_ints: shape.output_ints,
            output_halves: shape.output_halves,
            flags,
            bytecode: Vec::new(),
        }
    }

    /// Create a builder with the default flags.
    fn simple(shape: FProgramShape) -> Self {
        Self::new(shape, &[], 1)
    }

    /// Return the total number of input registers.
    fn input_count(&self) -> usize {
        self.input_floats + self.input_ints + self.input_halves
    }

    /// Return the base register index of the input register bank.
    fn input_base(&self) -> usize {
        self.num_temps + self.constants.len()
    }

    /// Return the base register index of the output register bank.
    fn output_base(&self) -> usize {
        self.input_base() + self.input_count() * 2
    }

    /// Return an input register by flat index.
    fn input_reg(&self, index: usize) -> u16 {
        (self.input_base() + index) as u16
    }

    /// Return the constant register at an index within the constant bank.
    fn const_reg(&self, index: usize) -> u16 {
        (self.num_temps + index) as u16
    }

    /// Return the register holding the keep-all mask constant.
    fn keep_reg(&self) -> u16 {
        self.const_reg(0)
    }

    /// Return a temp register by index.
    fn temp_reg(&self, index: usize) -> u16 {
        index as u16
    }

    /// Return a float output register by index.
    fn float_output_reg(&self, index: usize) -> u16 {
        (self.output_base() + index) as u16
    }

    /// Return an int output register by index.
    fn int_output_reg(&self, index: usize) -> u16 {
        (self.output_base() + self.output_floats + index) as u16
    }

    /// Return a half output register by index.
    fn half_output_reg(&self, index: usize) -> u16 {
        (self.output_base() + self.output_floats + self.output_ints + index) as u16
    }

    /// Emit a standard operand opcode.
    fn emit_op(&mut self, op: vector_vm::EVectorVMOp, inputs: &[u16], outputs: &[u16]) {
        self.bytecode.push(op as u8);
        for value in inputs {
            self.bytecode.extend_from_slice(&value.to_le_bytes());
        }
        for value in outputs {
            self.bytecode.extend_from_slice(&value.to_le_bytes());
        }
    }

    /// Emit acquireindex for one output data set.
    fn emit_acquireindex(&mut self, keep: u16, data_set: u8) {
        self.bytecode
            .push(vector_vm::EVectorVMOp::acquireindex as u8);
        self.bytecode.extend_from_slice(&keep.to_le_bytes());
        self.bytecode.push(data_set);
    }

    /// Emit exec_index or exec_indexf with its single output operand.
    fn emit_exec_index(&mut self, output: u16, as_float: bool) {
        self.bytecode.push(if as_float {
            vector_vm::EVectorVMOp::exec_indexf as u8
        } else {
            vector_vm::EVectorVMOp::exec_index as u8
        });
        self.bytecode.extend_from_slice(&output.to_le_bytes());
    }

    /// Emit update_id for one data set.
    fn emit_update_id(&mut self, reg0: u16, reg1: u16, data_set: u8) {
        self.bytecode.push(vector_vm::EVectorVMOp::update_id as u8);
        self.bytecode.extend_from_slice(&reg0.to_le_bytes());
        self.bytecode.extend_from_slice(&reg1.to_le_bytes());
        self.bytecode.push(data_set);
    }

    /// Emit acquire_id for one data set.
    fn emit_acquire_id(&mut self, reg0: u16, reg1: u16, data_set: u8) {
        self.bytecode.push(vector_vm::EVectorVMOp::acquire_id as u8);
        self.bytecode.extend_from_slice(&reg0.to_le_bytes());
        self.bytecode.extend_from_slice(&reg1.to_le_bytes());
        self.bytecode.push(data_set);
    }

    /// Emit one outputdata instruction with a single source and destination.
    fn emit_output(
        &mut self,
        op: vector_vm::EVectorVMOp,
        data_set: u8,
        source: u16,
        destination: u16,
    ) {
        self.bytecode.push(op as u8);
        self.bytecode.push(1);
        self.bytecode.push(data_set);
        self.bytecode.extend_from_slice(&source.to_le_bytes());
        self.bytecode.extend_from_slice(&destination.to_le_bytes());
    }

    /// Emit an external function call with all of its operands.
    fn emit_external_call(&mut self, function_index: u16, operands: &[u16]) {
        self.bytecode
            .push(vector_vm::EVectorVMOp::external_func_call as u8);
        self.bytecode
            .extend_from_slice(&function_index.to_le_bytes());
        for operand in operands {
            self.bytecode.extend_from_slice(&operand.to_le_bytes());
        }
    }

    /// Build a data set view with padded input and output columns.
    fn make_data_set(
        &self,
        num_instances: usize,
        input_columns: &[Vec<u32>],
    ) -> vector_vm::FDataSetMeta {
        let padded = ((num_instances + 3) & !3) + 8;
        let mut inputs = Vec::with_capacity(self.input_count());
        for index in 0..self.input_count() {
            let mut column = vec![0u32; padded];
            if let Some(source) = input_columns.get(index) {
                let count = source.len().min(padded);
                column[..count].copy_from_slice(&source[..count]);
            }
            inputs.push(column);
        }
        let output_count = self.output_floats + self.output_ints + self.output_halves;
        let outputs = vec![vec![0u32; padded]; output_count];
        vector_vm::FDataSetMeta::new(
            inputs,
            outputs,
            [
                0,
                self.input_floats as u32,
                (self.input_floats + self.input_ints) as u32,
            ],
            [
                0,
                self.output_floats as u32,
                (self.output_floats + self.output_ints) as u32,
            ],
        )
    }

    /// Finish the bytecode and produce the optimized program and constant table.
    fn finish(mut self) -> (FVectorVMOptimizedProgram, Vec<u32>) {
        self.bytecode.push(vector_vm::EVectorVMOp::done as u8);
        self.bytecode.extend_from_slice(&[0u8; 8]);
        let mut input_remap = Vec::new();
        for index in 0..self.input_floats {
            input_remap.push(index as u16);
        }
        for index in 0..self.input_ints {
            input_remap.push(index as u16);
        }
        for index in 0..self.input_halves {
            input_remap.push(index as u16);
        }
        let input_count = self.input_count();
        let input_data_set_offsets = if input_count > 0 {
            vec![
                0,
                self.input_floats as u16,
                (self.input_floats + self.input_ints) as u16,
                input_count as u16,
                input_count as u16,
                input_count as u16,
                input_count as u16,
                0,
            ]
        } else {
            Vec::new()
        };
        let mut output_remap_data_type = Vec::new();
        let mut output_remap_dst = Vec::new();
        for index in 0..self.output_floats {
            output_remap_data_type.push(0);
            output_remap_dst.push(index as u16);
        }
        for index in 0..self.output_ints {
            output_remap_data_type.push(1);
            output_remap_dst.push(index as u16);
        }
        for index in 0..self.output_halves {
            output_remap_data_type.push(2);
            output_remap_dst.push(index as u16);
        }
        let output_count = self.output_floats + self.output_ints + self.output_halves;
        let program = FVectorVMOptimizedProgram {
            bytecode: self.bytecode.clone(),
            const_remap: (0..self.constants.len())
                .map(|index| index as u16)
                .collect(),
            input_remap_table: input_remap,
            input_data_set_offsets,
            output_remap_data_set_idx: vec![0; output_count],
            output_remap_data_type,
            output_remap_dst,
            ext_fn_num_inputs: Vec::new(),
            ext_fn_num_outputs: Vec::new(),
            max_output_data_set: if output_count > 0 { 1 } else { 0 },
            num_consts_alloced: self.constants.len() as u16,
            num_temp_registers: self.num_temps as u32,
            num_no_advance_inputs: 0,
            num_output_instructions: output_count as u16,
            max_ext_fn_registers: 0,
            num_dummy_regs_req: 0,
            max_ext_fn_used: -1,
            flags: self.flags,
        };
        (program, self.constants)
    }
}

/// Execute one optimized program and return its internal sizing and data sets.
fn execute_program(
    program: FVectorVMOptimizedProgram,
    constants: Vec<u32>,
    data_sets: Vec<vector_vm::FDataSetMeta>,
    num_instances: usize,
    ext_functions: &[vector_vm::FVMExternalFunction],
    user_ptrs: &[vector_vm::FVMUserPtr],
) -> Result<(FVectorVMExecInternal, Vec<vector_vm::FDataSetMeta>), String> {
    let ext_table: Vec<FVectorVMExtFunctionData> = program
        .ext_fn_num_inputs
        .iter()
        .zip(program.ext_fn_num_outputs.iter())
        .map(|(inputs, outputs)| FVectorVMExtFunctionData {
            function: None,
            num_inputs: *inputs,
            num_outputs: *outputs,
        })
        .collect();
    let context = bridge::freeze_optimized_program(&program, &ext_table, 0)?;
    let mut state = runtime::alloc_vector_vm_state(&context, EContextDataVerification::Verify)?;
    let mut data_sets = data_sets;
    let constants = [vector_vm::FVectorVMConstantTable { data: constants }];
    let internal = {
        let mut exec_ctx = FVectorVMExecContext {
            internal: FVectorVMExecInternal::default(),
            vvm_state: &mut state,
            data_sets: &mut data_sets,
            ext_function_table: ext_functions,
            user_ptr_table: user_ptrs,
            num_instances: num_instances as i32,
            constant_tables: &constants,
        };
        runtime::exec_vector_vm_state(&mut exec_ctx);
        exec_ctx.internal
    };
    Ok((internal, data_sets))
}

/// Pad float values into a raw bit column.
fn float_column(values: &[f32], length: usize) -> Vec<u32> {
    let mut column = vec![0u32; length];
    for (index, value) in values.iter().enumerate() {
        column[index] = value.to_bits();
    }
    column
}

/// Pad raw 32-bit values into a column.
fn raw_column(values: &[u32], length: usize) -> Vec<u32> {
    let mut column = vec![0u32; length];
    for (index, value) in values.iter().enumerate() {
        column[index] = *value;
    }
    column
}

/// Compare two float bit patterns within a small absolute/relative tolerance.
fn close(left: f32, right: f32) -> bool {
    (left - right).abs() <= 1.0e-5 * (1.0 + left.abs().max(right.abs()))
}

/// Check MUL/ADD and float comparisons across all output columns.
fn basic_float_ops() -> Result<(), String> {
    let instances = 8usize;
    let padded = ((instances + 3) & !3) + 8;
    let a = [1.0f32, 0.5, 2.0, 3.0, 4.0, 0.25, 8.0, 10.0];
    let b = [2.0f32, 4.0, 0.5, 1.5, 0.25, 3.0, 2.0, 5.0];
    let c = [0.5f32, 0.25, 1.0, 2.0, 3.0, 0.5, 1.5, 0.75];
    let masks = [
        0xFFFF_FFFFu32,
        0,
        0xFFFF_FFFF,
        0,
        0,
        0xFFFF_FFFF,
        0,
        0xFFFF_FFFF,
    ];
    let mut builder = FProgramBuilder::simple(FProgramShape {
        input_floats: 4,
        output_floats: 12,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.keep_reg(), 0);
    let ops = [
        (vector_vm::EVectorVMOp::add, vec![0usize, 1], 0usize),
        (vector_vm::EVectorVMOp::sub, vec![0, 1], 1),
        (vector_vm::EVectorVMOp::mul, vec![0, 1], 2),
        (vector_vm::EVectorVMOp::div, vec![0, 1], 3),
        (vector_vm::EVectorVMOp::mad, vec![0, 1, 2], 4),
        (vector_vm::EVectorVMOp::lerp, vec![0, 1, 2], 5),
        (vector_vm::EVectorVMOp::rcp, vec![0], 6),
        (vector_vm::EVectorVMOp::sqrt, vec![0], 7),
        (vector_vm::EVectorVMOp::clamp, vec![0, 1, 2], 8),
        (vector_vm::EVectorVMOp::select, vec![3, 0, 1], 9),
        (vector_vm::EVectorVMOp::cmplt, vec![0, 1], 10),
        (vector_vm::EVectorVMOp::cmplt_select, vec![0, 1, 2, 3], 11),
    ];
    for (op, inputs, output) in ops {
        let input_regs: Vec<u16> = inputs
            .iter()
            .map(|index| builder.input_reg(*index))
            .collect();
        builder.emit_op(op, &input_regs, &[builder.float_output_reg(output)]);
    }
    for output in 0..12 {
        let register = builder.float_output_reg(output);
        builder.emit_output(
            vector_vm::EVectorVMOp::outputdata_float,
            0,
            register,
            register,
        );
    }
    let data_set = builder.make_data_set(
        instances,
        &[
            float_column(&a, padded),
            float_column(&b, padded),
            float_column(&c, padded),
            raw_column(&masks, padded),
        ],
    );
    let (program, constants) = builder.finish();
    let empty_functions: [vector_vm::FVMExternalFunction; 0] = [];
    let empty_ptrs: [vector_vm::FVMUserPtr; 0] = [];
    let (_, data_sets) = execute_program(
        program,
        constants,
        vec![data_set],
        instances,
        &empty_functions,
        &empty_ptrs,
    )?;
    let outputs = &data_sets[0].output_registers;
    for index in 0..instances {
        let ai = a[index];
        let bi = b[index];
        let ci = c[index];
        let abits = ai.to_bits();
        let bbits = bi.to_bits();
        let cbits = ci.to_bits();
        let mask = masks[index];
        let less = if ai < bi { 0xFFFF_FFFF } else { 0 };
        let expected = [
            (ai + bi).to_bits(),
            (ai - bi).to_bits(),
            (ai * bi).to_bits(),
            (ai / bi).to_bits(),
            (ai * bi + ci).to_bits(),
            (ai + ci * (bi - ai)).to_bits(),
            (1.0 / ai).to_bits(),
            ai.sqrt().to_bits(),
            ai.max(bi).min(ci).to_bits(),
            ((mask & abits) | (!mask & bbits)),
            less,
            ((less & cbits) | (!less & mask)),
        ];
        for (column, bits) in expected.iter().enumerate() {
            let actual = outputs[column][index];
            if matches!(column, 0..=3 | 9..=11) {
                assert_eq!(actual, *bits, "column {column} instance {index}");
            } else {
                assert!(
                    close(f32::from_bits(actual), f32::from_bits(*bits)),
                    "column {column} instance {index}: {actual:08x} vs {bits:08x}"
                );
            }
        }
    }
    Ok(())
}

/// Exercise integer arithmetic, bit ops, compares and casts.
fn int_ops() -> Result<(), String> {
    let instances = 8usize;
    let padded = ((instances + 3) & !3) + 8;
    let floats = [1.75f32, -2.5, 3.9, 0.0, 7.25, -0.5, 100.5, -3.0];
    let left = [1i32, -2, 7, -13, 100000, -100, 3, 5];
    let right = [2i32, 3, -1, 4, 7, -3, 5, 1];
    let mut builder = FProgramBuilder::simple(FProgramShape {
        input_floats: 1,
        input_ints: 2,
        output_floats: 1,
        output_ints: 10,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.keep_reg(), 0);
    let float_input = builder.input_reg(0);
    let left_input = builder.input_reg(1);
    let right_input = builder.input_reg(2);
    builder.emit_op(
        vector_vm::EVectorVMOp::i2f,
        &[left_input],
        &[builder.float_output_reg(0)],
    );
    let ops = [
        (vector_vm::EVectorVMOp::addi, vec![left_input, right_input]),
        (vector_vm::EVectorVMOp::subi, vec![left_input, right_input]),
        (vector_vm::EVectorVMOp::muli, vec![left_input, right_input]),
        (vector_vm::EVectorVMOp::divi, vec![left_input, right_input]),
        (vector_vm::EVectorVMOp::absi, vec![left_input]),
        (
            vector_vm::EVectorVMOp::bit_and,
            vec![left_input, right_input],
        ),
        (
            vector_vm::EVectorVMOp::bit_lshift,
            vec![left_input, right_input],
        ),
        (
            vector_vm::EVectorVMOp::bit_rshift,
            vec![left_input, right_input],
        ),
        (
            vector_vm::EVectorVMOp::cmplti,
            vec![left_input, right_input],
        ),
        (vector_vm::EVectorVMOp::f2i, vec![float_input]),
    ];
    for (output, (op, inputs)) in ops.iter().enumerate() {
        builder.emit_op(*op, inputs, &[builder.int_output_reg(output)]);
    }
    for output in 0..1 {
        let register = builder.float_output_reg(output);
        builder.emit_output(
            vector_vm::EVectorVMOp::outputdata_float,
            0,
            register,
            register,
        );
    }
    for output in 0..10 {
        let register = builder.int_output_reg(output);
        builder.emit_output(
            vector_vm::EVectorVMOp::outputdata_int32,
            0,
            register,
            register,
        );
    }
    let data_set = builder.make_data_set(
        instances,
        &[
            float_column(&floats, padded),
            raw_column(
                &left.iter().map(|value| *value as u32).collect::<Vec<_>>(),
                padded,
            ),
            raw_column(
                &right.iter().map(|value| *value as u32).collect::<Vec<_>>(),
                padded,
            ),
        ],
    );
    let (program, constants) = builder.finish();
    let empty_functions: [vector_vm::FVMExternalFunction; 0] = [];
    let empty_ptrs: [vector_vm::FVMUserPtr; 0] = [];
    let (_, data_sets) = execute_program(
        program,
        constants,
        vec![data_set],
        instances,
        &empty_functions,
        &empty_ptrs,
    )?;
    let outputs = &data_sets[0].output_registers;
    for index in 0..instances {
        let a = left[index];
        let b = right[index];
        let float_bits = floats[index].to_bits();
        let expected_float = (a as f32).to_bits();
        assert_eq!(outputs[0][index], expected_float, "i2f {index}");
        let expected = [
            a.wrapping_add(b) as u32,
            a.wrapping_sub(b) as u32,
            a.wrapping_mul(b) as u32,
            (a / b) as u32,
            a.wrapping_abs() as u32,
            (left[index] & right[index]) as u32,
            (a << (b & 31)) as u32,
            ((a >> (b & 31)) as u32),
            if a < b { 0xFFFF_FFFF } else { 0 },
            if !(floats[index] > -2147483648.0 && floats[index] < 2147483648.0) {
                0x8000_0000
            } else {
                floats[index] as i32 as u32
            },
        ];
        for (column, bits) in expected.iter().enumerate() {
            assert_eq!(
                outputs[column + 1][index],
                *bits,
                "column {column} instance {index} float {float_bits:08x}"
            );
        }
    }
    Ok(())
}

/// Exercise fused arithmetic, selects and sin/cos.
fn fused_ops() -> Result<(), String> {
    let instances = 8usize;
    let padded = ((instances + 3) & !3) + 8;
    let a = [1.0f32, 0.5, 2.0, 3.0, 4.0, 0.25, 8.0, 10.0];
    let b = [2.0f32, 4.0, 0.5, 1.5, 0.25, 3.0, 2.0, 5.0];
    let c = [0.5f32, 0.25, 1.0, 2.0, 3.0, 0.5, 1.5, 0.75];
    let d = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
    let e = [0.25f32, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
    let masks = [
        0xFFFF_FFFFu32,
        0,
        0xFFFF_FFFF,
        0,
        0,
        0xFFFF_FFFF,
        0,
        0xFFFF_FFFF,
    ];
    let mut builder = FProgramBuilder::simple(FProgramShape {
        input_floats: 6,
        output_floats: 14,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.keep_reg(), 0);
    builder.emit_op(
        vector_vm::EVectorVMOp::add_add,
        &[
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(2),
        ],
        &[builder.float_output_reg(0)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::mad_add,
        &[
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(2),
            builder.input_reg(3),
        ],
        &[builder.float_output_reg(1)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::mad_sub0,
        &[
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(2),
            builder.input_reg(3),
        ],
        &[builder.float_output_reg(2)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::mad_mul,
        &[
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(2),
            builder.input_reg(3),
        ],
        &[builder.float_output_reg(3)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::add_mad1,
        &[
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(2),
            builder.input_reg(3),
        ],
        &[builder.float_output_reg(4)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::sub_neg,
        &[builder.input_reg(0), builder.input_reg(1)],
        &[builder.float_output_reg(5)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::mul_add,
        &[
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(2),
        ],
        &[builder.float_output_reg(6)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::mul_mul,
        &[
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(2),
        ],
        &[builder.float_output_reg(7)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::mad_mad0,
        &[
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(2),
            builder.input_reg(3),
            builder.input_reg(4),
        ],
        &[builder.float_output_reg(8)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::select_mul,
        &[
            builder.input_reg(5),
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(3),
        ],
        &[builder.float_output_reg(9)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::select_add,
        &[
            builder.input_reg(5),
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(3),
        ],
        &[builder.float_output_reg(10)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::cmplt_logic_and,
        &[
            builder.input_reg(0),
            builder.input_reg(1),
            builder.input_reg(5),
        ],
        &[builder.float_output_reg(11)],
    );
    builder.emit_op(
        vector_vm::EVectorVMOp::sin_cos,
        &[builder.input_reg(0)],
        &[builder.float_output_reg(12), builder.float_output_reg(13)],
    );
    for output in 0..14 {
        let register = builder.float_output_reg(output);
        builder.emit_output(
            vector_vm::EVectorVMOp::outputdata_float,
            0,
            register,
            register,
        );
    }
    let data_set = builder.make_data_set(
        instances,
        &[
            float_column(&a, padded),
            float_column(&b, padded),
            float_column(&c, padded),
            float_column(&d, padded),
            float_column(&e, padded),
            raw_column(&masks, padded),
        ],
    );
    let (program, constants) = builder.finish();
    let empty_functions: [vector_vm::FVMExternalFunction; 0] = [];
    let empty_ptrs: [vector_vm::FVMUserPtr; 0] = [];
    let (_, data_sets) = execute_program(
        program,
        constants,
        vec![data_set],
        instances,
        &empty_functions,
        &empty_ptrs,
    )?;
    let outputs = &data_sets[0].output_registers;
    for index in 0..instances {
        let ai = a[index];
        let bi = b[index];
        let ci = c[index];
        let di = d[index];
        let ei = e[index];
        let mask = masks[index];
        let selected = if mask == 0 { bi } else { ai };
        let expected = [
            (ai + bi + ci).to_bits(),
            (ai * bi + ci + di).to_bits(),
            (ai * bi + ci - di).to_bits(),
            ((ai * bi + ci) * di).to_bits(),
            (ci * di + (ai + bi)).to_bits(),
            (0.0 - (ai - bi)).to_bits(),
            (ai * bi + ci).to_bits(),
            (ai * bi * ci).to_bits(),
            (di * ei + (ai * bi + ci)).to_bits(),
            (selected * di).to_bits(),
            (selected + di).to_bits(),
            ((if ai < bi { 0xFFFF_FFFF } else { 0 }) & mask),
            ai.sin().to_bits(),
            ai.cos().to_bits(),
        ];
        for (column, bits) in expected.iter().enumerate() {
            if column == 11 {
                assert_eq!(
                    outputs[column][index], *bits,
                    "column {column} instance {index}"
                );
            } else {
                assert!(
                    close(
                        f32::from_bits(outputs[column][index]),
                        f32::from_bits(*bits)
                    ),
                    "column {column} instance {index}"
                );
            }
        }
    }
    Ok(())
}

/// Force multi-chunk execution through a large temp-register count.
fn chunking() -> Result<(), String> {
    let instances = 1000usize;
    let padded = ((instances + 3) & !3) + 8;
    let a: Vec<f32> = (0..instances).map(|index| index as f32).collect();
    let b: Vec<f32> = (0..instances).map(|index| index as f32 * 0.5).collect();
    let mut builder = FProgramBuilder::simple(FProgramShape {
        num_temps: 1000,
        input_floats: 2,
        output_floats: 1,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.keep_reg(), 0);
    builder.emit_op(
        vector_vm::EVectorVMOp::add,
        &[builder.input_reg(0), builder.input_reg(1)],
        &[builder.temp_reg(0)],
    );
    builder.emit_output(
        vector_vm::EVectorVMOp::outputdata_float,
        0,
        builder.temp_reg(0),
        builder.float_output_reg(0),
    );
    let data_set = builder.make_data_set(
        instances,
        &[float_column(&a, padded), float_column(&b, padded)],
    );
    let (program, constants) = builder.finish();
    let empty_functions: [vector_vm::FVMExternalFunction; 0] = [];
    let empty_ptrs: [vector_vm::FVMUserPtr; 0] = [];
    let (internal, data_sets) = execute_program(
        program,
        constants,
        vec![data_set],
        instances,
        &empty_functions,
        &empty_ptrs,
    )?;
    assert!(internal.max_instances_per_chunk > 0);
    assert!(internal.max_instances_per_chunk < instances as u32);
    assert!(internal.max_chunks_per_batch > 1);
    for index in 0..instances {
        let expected = a[index] + b[index];
        assert_eq!(
            data_sets[0].output_registers[0][index],
            expected.to_bits(),
            "instance {index}"
        );
    }
    assert_eq!(data_sets[0].data_set_access_index, instances as i32 - 1);
    Ok(())
}

/// Verify acquireindex compaction and exec_index output.
fn output_compaction() -> Result<(), String> {
    let instances = 8usize;
    let padded = ((instances + 3) & !3) + 8;
    let keep = [
        0x8000_0000u32,
        0,
        0x8000_0000,
        0x8000_0000,
        0,
        0x8000_0000,
        0,
        0,
    ];
    let values = [10.0f32, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0];
    let mut builder = FProgramBuilder::simple(FProgramShape {
        input_floats: 2,
        output_floats: 1,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.input_reg(0), 0);
    builder.emit_output(
        vector_vm::EVectorVMOp::outputdata_float,
        0,
        builder.input_reg(1),
        builder.float_output_reg(0),
    );
    let data_set = builder.make_data_set(
        instances,
        &[raw_column(&keep, padded), float_column(&values, padded)],
    );
    let (program, constants) = builder.finish();
    let empty_functions: [vector_vm::FVMExternalFunction; 0] = [];
    let empty_ptrs: [vector_vm::FVMUserPtr; 0] = [];
    let (_, data_sets) = execute_program(
        program,
        constants,
        vec![data_set],
        instances,
        &empty_functions,
        &empty_ptrs,
    )?;
    assert_eq!(data_sets[0].data_set_access_index, 3);
    let expected = [10.0f32, 30.0, 40.0, 60.0];
    for (index, value) in expected.iter().enumerate() {
        assert_eq!(data_sets[0].output_registers[0][index], value.to_bits());
    }
    let mut builder = FProgramBuilder::simple(FProgramShape {
        output_ints: 1,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.keep_reg(), 0);
    builder.emit_exec_index(builder.int_output_reg(0), false);
    builder.emit_output(
        vector_vm::EVectorVMOp::outputdata_int32,
        0,
        builder.int_output_reg(0),
        builder.int_output_reg(0),
    );
    let data_set = builder.make_data_set(7, &[]);
    let (program, constants) = builder.finish();
    let (_, data_sets) = execute_program(
        program,
        constants,
        vec![data_set],
        7,
        &empty_functions,
        &empty_ptrs,
    )?;
    for (index, value) in data_sets[0].output_registers[0].iter().take(7).enumerate() {
        assert_eq!(*value, index as u32);
    }
    Ok(())
}

/// Verify half input conversion.
fn half_input() -> Result<(), String> {
    let instances = 8usize;
    let padded = ((instances + 3) & !3) + 8;
    let halfs = [
        0x3C00u32, 0x4000, 0xBC00, 0x3800, 0x0000, 0x7BFF, 0x0001, 0x8000,
    ];
    let mut builder = FProgramBuilder::simple(FProgramShape {
        input_halves: 1,
        output_floats: 1,
        output_halves: 1,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.keep_reg(), 0);
    builder.emit_op(
        vector_vm::EVectorVMOp::half_to_float,
        &[builder.input_reg(0)],
        &[builder.float_output_reg(0)],
    );
    builder.emit_output(
        vector_vm::EVectorVMOp::outputdata_float,
        0,
        builder.float_output_reg(0),
        builder.float_output_reg(0),
    );
    builder.emit_output(
        vector_vm::EVectorVMOp::outputdata_half,
        0,
        builder.float_output_reg(0),
        builder.half_output_reg(0),
    );
    let data_set = builder.make_data_set(instances, &[raw_column(&halfs, padded)]);
    let (program, constants) = builder.finish();
    let empty_functions: [vector_vm::FVMExternalFunction; 0] = [];
    let empty_ptrs: [vector_vm::FVMUserPtr; 0] = [];
    let (_, data_sets) = execute_program(
        program,
        constants,
        vec![data_set],
        instances,
        &empty_functions,
        &empty_ptrs,
    )?;
    let expected = [
        1.0f32.to_bits(),
        2.0f32.to_bits(),
        (-1.0f32).to_bits(),
        0.5f32.to_bits(),
        0.0f32.to_bits(),
        65504.0f32.to_bits(),
        5.9604645e-8f32.to_bits(),
        (-0.0f32).to_bits(),
    ];
    for (index, value) in expected.iter().enumerate() {
        assert_eq!(
            data_sets[0].output_registers[0][index], *value,
            "instance {index}"
        );
    }
    for (index, value) in halfs.iter().enumerate() {
        assert_eq!(
            data_sets[0].output_registers[1][index] & 0xFFFF,
            *value,
            "half output instance {index}"
        );
    }
    Ok(())
}

/// Verify external function operands preserve input/output register aliasing.
fn external_function() -> Result<(), String> {
    let instances = 8usize;
    let padded = ((instances + 3) & !3) + 8;
    let a = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
    let b = [0.5f32, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5];
    let mut builder = FProgramBuilder::simple(FProgramShape {
        num_temps: 1,
        input_floats: 2,
        output_floats: 1,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.keep_reg(), 0);
    builder.emit_op(
        vector_vm::EVectorVMOp::add,
        &[builder.input_reg(0), builder.input_reg(1)],
        &[builder.temp_reg(0)],
    );
    builder.emit_external_call(0, &[builder.temp_reg(0), builder.temp_reg(0)]);
    builder.emit_output(
        vector_vm::EVectorVMOp::outputdata_float,
        0,
        builder.temp_reg(0),
        builder.float_output_reg(0),
    );
    let data_set = builder.make_data_set(
        instances,
        &[float_column(&a, padded), float_column(&b, padded)],
    );
    let (mut program, constants) = builder.finish();
    program.ext_fn_num_inputs = vec![1];
    program.ext_fn_num_outputs = vec![1];
    program.max_ext_fn_registers = 2;
    program.max_ext_fn_used = 0;
    let function: vector_vm::FVMExternalFunction = Arc::new(
        |context: &mut vector_vm::FVectorVMExternalFunctionContext| {
            let input = context.get_next_register();
            let output = context.get_next_register();
            let count = context.get_num_instances();
            for instance in 0..count {
                let value = input.get_f32(instance) + 1.0;
                output.set_f32(instance, value);
            }
        },
    );
    let functions = [function];
    let empty_ptrs: [vector_vm::FVMUserPtr; 0] = [];
    let (_, data_sets) = execute_program(
        program,
        constants,
        vec![data_set],
        instances,
        &functions,
        &empty_ptrs,
    )?;
    for index in 0..instances {
        let expected = a[index] + b[index] + 1.0;
        assert_eq!(
            data_sets[0].output_registers[0][index],
            expected.to_bits(),
            "instance {index}"
        );
    }
    Ok(())
}

/// Verify update_id and acquire_id persistent ID state.
fn persistent_ids() -> Result<(), String> {
    let instances = 8usize;
    let padded = ((instances + 3) & !3) + 8;
    let keep = [
        0x8000_0000u32,
        0,
        0x8000_0000,
        0x8000_0000,
        0,
        0x8000_0000,
        0,
        0,
    ];
    let ids = [10u32, 11, 12, 13, 14, 15, 16, 17];
    let mut builder = FProgramBuilder::simple(FProgramShape {
        input_ints: 2,
        output_floats: 1,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.input_reg(0), 0);
    builder.emit_update_id(builder.input_reg(1), builder.input_reg(0), 0);
    let mut data_set = builder.make_data_set(
        instances,
        &[raw_column(&keep, padded), raw_column(&ids, padded)],
    );
    data_set.id_tables = Some(vector_vm::FDataSetIDTables {
        id_table: vec![-1; 32],
        free_id_table: vec![0; 16],
        spawned_ids_table: Vec::new(),
        num_free_ids: 0,
        num_spawned_ids: 0,
        max_used_id: -1,
        id_acquire_tag: 0,
    });
    let (program, constants) = builder.finish();
    let empty_functions: [vector_vm::FVMExternalFunction; 0] = [];
    let empty_ptrs: [vector_vm::FVMUserPtr; 0] = [];
    let (_, data_sets) = execute_program(
        program,
        constants,
        vec![data_set],
        instances,
        &empty_functions,
        &empty_ptrs,
    )?;
    let state = data_sets[0]
        .id_tables
        .as_ref()
        .ok_or_else(|| "missing ID state".to_string())?;
    assert_eq!(state.id_table[10], 0);
    assert_eq!(state.id_table[12], 1);
    assert_eq!(state.id_table[13], 2);
    assert_eq!(state.id_table[15], 3);
    assert_eq!(state.num_free_ids, 4);
    assert_eq!(state.max_used_id, 15);
    assert_eq!(&state.free_id_table[..4], &[11, 14, 16, 17]);

    let mut builder = FProgramBuilder::simple(FProgramShape {
        input_ints: 1,
        output_ints: 2,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.input_reg(0), 0);
    builder.emit_acquire_id(builder.int_output_reg(0), builder.int_output_reg(1), 0);
    builder.emit_output(
        vector_vm::EVectorVMOp::outputdata_int32,
        0,
        builder.int_output_reg(0),
        builder.int_output_reg(0),
    );
    builder.emit_output(
        vector_vm::EVectorVMOp::outputdata_int32,
        0,
        builder.int_output_reg(1),
        builder.int_output_reg(1),
    );
    let keep_all = [0x8000_0000u32; 8];
    let mut data_set = builder.make_data_set(instances, &[raw_column(&keep_all, padded)]);
    data_set.id_tables = Some(vector_vm::FDataSetIDTables {
        id_table: vec![-1; 4],
        free_id_table: vec![
            100, 101, 102, 103, 104, 105, 106, 107, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
        spawned_ids_table: Vec::new(),
        num_free_ids: 8,
        num_spawned_ids: 2,
        max_used_id: -1,
        id_acquire_tag: 7,
    });
    let (program, constants) = builder.finish();
    let (_, data_sets) = execute_program(
        program,
        constants,
        vec![data_set],
        instances,
        &empty_functions,
        &empty_ptrs,
    )?;
    let state = data_sets[0]
        .id_tables
        .as_ref()
        .ok_or_else(|| "missing ID state".to_string())?;
    assert_eq!(state.num_free_ids, 0);
    assert_eq!(state.num_spawned_ids, 10);
    let outputs = &data_sets[0].output_registers;
    let expected = [107u32, 106, 105, 104, 103, 102, 101, 100];
    for index in 0..instances {
        assert_eq!(outputs[0][index], expected[index]);
        assert_eq!(outputs[1][index], 7);
    }
    Ok(())
}

/// Exercise data buffer allocation, instance removal and copy-on-allocate.
fn data_set_operations() -> Result<(), String> {
    let compiled = Arc::new(FNiagaraDataSetCompiledData {
        total_float_components: 2,
        requires_persistent_ids: false,
        sim_target: ENiagaraSimTarget::CPUSim,
        ..FNiagaraDataSetCompiledData::default()
    });
    let mut data_set = FNiagaraDataSet::new();
    data_set.init(Some(compiled), 2);
    {
        let buffer = data_set.begin_simulate(false)?;
        buffer.allocate(4, false);
        buffer.set_num_instances(4);
        assert_eq!(buffer.get_float_stride(), 32);
        let Some(first) = buffer.get_float_component_mut(0) else {
            return Err("Missing float component 0".into());
        };
        first[..4].copy_from_slice(&[1u32, 2, 3, 4]);
        let Some(second) = buffer.get_float_component_mut(1) else {
            return Err("Missing float component 1".into());
        };
        second[..4].copy_from_slice(&[10u32, 20, 30, 40]);
    }
    data_set.end_simulate(true)?;
    {
        let buffer = data_set
            .get_current_data()
            .ok_or_else(|| "Missing current data".to_string())?;
        assert_eq!(buffer.get_num_instances(), 4);
        assert_eq!(buffer.get_num_instances_allocated(), 4);
        let component = buffer
            .get_float_component(0)
            .ok_or_else(|| "Missing current float component".to_string())?;
        assert_eq!(&component[..4], &[1, 2, 3, 4]);
    }
    data_set.begin_simulate(false)?;
    data_set.allocate(4, true)?;
    {
        let buffer = data_set
            .get_destination_data_mut()
            .ok_or_else(|| "Missing destination data".to_string())?;
        buffer.kill_instance(1);
        assert_eq!(buffer.get_num_instances(), 3);
        let component = buffer
            .get_float_component(0)
            .ok_or_else(|| "Missing destination float component".to_string())?;
        assert_eq!(&component[..3], &[1, 4, 3]);
        let second = buffer
            .get_float_component(1)
            .ok_or_else(|| "Missing destination float component 1".to_string())?;
        assert_eq!(&second[..3], &[10, 40, 30]);
    }
    data_set.end_simulate(true)?;
    {
        data_set.begin_simulate(false)?;
        data_set.allocate(3, true)?;
        let destination = data_set
            .get_destination_data()
            .ok_or_else(|| "Missing destination data".to_string())?;
        assert_eq!(destination.get_num_instances(), 3);
        let component = destination
            .get_float_component(0)
            .ok_or_else(|| "Missing copied float component".to_string())?;
        assert_eq!(&component[..3], &[1, 4, 3]);
        let second = destination
            .get_float_component(1)
            .ok_or_else(|| "Missing copied float component 1".to_string())?;
        assert_eq!(&second[..3], &[10, 40, 30]);
    }
    data_set.end_simulate(true)?;
    Ok(())
}

/// Exercise the script execution context over a real Niagara data set.
fn script_execution_context() -> Result<(), String> {
    let instances = 8usize;
    let a = [0.0f32, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
    let b = [0.0f32, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5];
    let mut builder = FProgramBuilder::simple(FProgramShape {
        input_floats: 2,
        output_floats: 1,
        ..FProgramShape::default()
    });
    builder.emit_acquireindex(builder.keep_reg(), 0);
    builder.emit_op(
        vector_vm::EVectorVMOp::add,
        &[builder.input_reg(0), builder.input_reg(1)],
        &[builder.float_output_reg(0)],
    );
    builder.emit_output(
        vector_vm::EVectorVMOp::outputdata_float,
        0,
        builder.float_output_reg(0),
        builder.float_output_reg(0),
    );
    let (program, constants) = builder.finish();
    let ext_table: Vec<FVectorVMExtFunctionData> = Vec::new();
    let context_data = bridge::freeze_optimized_program(&program, &ext_table, 0)?;
    let mut execution_context =
        FNiagaraScriptExecutionContext::new(ENiagaraSystemSimulationScript::Update);
    execution_context.init(&context_data)?;
    let compiled = Arc::new(FNiagaraDataSetCompiledData {
        total_float_components: 2,
        requires_persistent_ids: false,
        sim_target: ENiagaraSimTarget::CPUSim,
        ..FNiagaraDataSetCompiledData::default()
    });
    let mut data_set = FNiagaraDataSet::new();
    data_set.init(Some(compiled), 2);
    {
        let buffer = data_set.begin_simulate(false)?;
        buffer.allocate(instances as u32, false);
        buffer.set_num_instances(instances as u32);
        let Some(first) = buffer.get_float_component_mut(0) else {
            return Err("Missing input float component 0".into());
        };
        for (index, value) in a.iter().enumerate() {
            first[index] = value.to_bits();
        }
        let Some(second) = buffer.get_float_component_mut(1) else {
            return Err("Missing input float component 1".into());
        };
        for (index, value) in b.iter().enumerate() {
            second[index] = value.to_bits();
        }
    }
    data_set.end_simulate(true)?;
    {
        data_set.begin_simulate(false)?;
        data_set.allocate(instances as i32, true)?;
    }
    let mut constant_table = FScriptExecutionConstantBufferTable::default();
    constant_table.add_typed_buffer(&constants);
    let data_sets = std::slice::from_mut(&mut data_set);
    execution_context.execute(data_sets, instances as i32, &constant_table)?;
    data_set.end_simulate(true)?;
    let current = data_set
        .get_current_data()
        .ok_or_else(|| "Missing script output data".to_string())?;
    assert_eq!(current.get_num_instances(), instances as u32);
    let output = current
        .get_float_component(0)
        .ok_or_else(|| "Missing script output component".to_string())?;
    for index in 0..instances {
        let expected = a[index] + b[index];
        assert_eq!(output[index], expected.to_bits(), "instance {index}");
    }
    Ok(())
}

/// Run all VectorVM parity checks.
pub fn run() -> Result<(), String> {
    basic_float_ops().map_err(|e| format!("VectorVM float ops: {e}"))?;
    int_ops().map_err(|e| format!("VectorVM int ops: {e}"))?;
    fused_ops().map_err(|e| format!("VectorVM fused ops: {e}"))?;
    chunking().map_err(|e| format!("VectorVM chunking: {e}"))?;
    output_compaction().map_err(|e| format!("VectorVM output: {e}"))?;
    half_input().map_err(|e| format!("VectorVM half input: {e}"))?;
    external_function().map_err(|e| format!("VectorVM external function: {e}"))?;
    persistent_ids().map_err(|e| format!("VectorVM IDs: {e}"))?;
    data_set_operations().map_err(|e| format!("Niagara data set: {e}"))?;
    script_execution_context().map_err(|e| format!("Niagara script context: {e}"))?;
    Ok(())
}
