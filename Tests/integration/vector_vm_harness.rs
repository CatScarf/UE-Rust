use super::vector_vm_reference::{
    FDataSetBuffers, FIDTables, FReferenceInterpreter, FTestCase, FTestExternalFunction,
};
use super::vector_vm_reference::{FTestOutput, FTestProgram};
use niagara::vector_vm::{
    EVectorVMOp, FDataSetIDTables, FDataSetMeta, FVMExternalFunction, FVectorVMConstantTable,
};
use niagara::vector_vm::{
    FVectorVMExternalFunctionContext, FVectorVMExternalRegister, bridge, get_op_name,
};
use niagara::vector_vm::{VVM_FLAG_OPT_SAVE_INTERMEDIATE_STATE, optimizer, runtime, types};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

const OUTPUT_SENTINEL: u32 = 0xCDCD_CDCD;
const HALF_OUTPUT_SENTINEL: u16 = 0xCDCD;
const MAX_REPORTED_MISMATCHES: usize = 8;

/// Default ID space size used across VectorVM persistent-ID tests.
pub const G_ID_SPACE: usize = 32768;

/// Exact floating-point and bit-level tolerance preset.
pub const G_EXACT_TOLERANCE: FFloatTolerance = FFloatTolerance::exact();

/// Small ULP tolerance covering fused and reassociated floating-point ops.
pub const G_FEW_ULPS_TOLERANCE: FFloatTolerance = FFloatTolerance::ulps(4, 1.0e-6);

/// Accepted floating-point deviation between reference evaluation and VM output.
#[derive(Clone, Copy, Debug, Default)]
pub struct FFloatTolerance {
    pub max_ulps: i64,
    pub max_abs_error: f32,
}

impl FFloatTolerance {
    /// Construct an exact bitwise float tolerance (including +0 vs -0 distinction).
    pub const fn exact() -> Self {
        Self {
            max_ulps: 0,
            max_abs_error: 0.0,
        }
    }

    /// Construct a combined ULP and near-zero absolute error bound.
    pub const fn ulps(max_ulps: i64, max_abs_error: f32) -> Self {
        Self {
            max_ulps,
            max_abs_error,
        }
    }
}

/// Tracks maximum observed ULP and near-zero absolute differences across comparisons.
#[derive(Clone, Copy, Debug, Default)]
pub struct FFloatErrorStats {
    pub max_ulps: i64,
    pub max_near_zero_abs_error: f32,
}

impl FFloatErrorStats {
    const NEAR_ZERO: f32 = 1.0 / 1024.0;

    /// Accumulate the error between two bit patterns into the running extrema.
    pub fn add(&mut self, expected_bits: u32, actual_bits: u32) {
        let expected = f32::from_bits(expected_bits);
        let actual = f32::from_bits(actual_bits);
        if expected_bits == actual_bits || expected.is_nan() || actual.is_nan() {
            return;
        }
        if expected.abs().min(actual.abs()) < Self::NEAR_ZERO {
            self.max_near_zero_abs_error =
                self.max_near_zero_abs_error.max((expected - actual).abs());
        } else {
            self.max_ulps = self
                .max_ulps
                .max(get_ulp_distance(expected_bits, actual_bits));
        }
    }
}

/// Optimized VectorVM metadata, human-readable IR, and frozen context bytes.
#[derive(Clone, Default)]
pub struct FOptimizedProgram {
    pub error_flags: u32,
    pub human_readable: String,
    pub context_data: Vec<u8>,
    pub num_temp_registers: u32,
    pub num_consts_remapped: u32,
    pub num_inputs_remapped: u32,
    pub num_no_advance_inputs: u32,
    pub num_input_data_sets: u32,
    pub num_outputs_remapped: u32,
    pub num_output_instructions: u32,
    pub max_output_data_set: u32,
    pub num_ext_fns: u32,
    pub max_ext_fn_registers: u32,
    pub num_dummy_regs_req: u32,
    pub max_ext_fn_used: i32,
    pub flags: u32,
    pub optimized_bytecode: Vec<u8>,
    pub const_remap: Vec<u16>,
    pub input_remap_table: Vec<u16>,
    pub input_data_set_offsets: Vec<u16>,
    pub output_remap_data_set_idx: Vec<u8>,
    pub output_remap_data_type: Vec<u16>,
    pub output_remap_dst: Vec<u16>,
    pub ext_fn_inputs_outputs: Vec<(i32, i32)>,
}

impl FOptimizedProgram {
    /// Format a golden snapshot matching the UE 6 test harness snapshot layout.
    pub fn make_snapshot(&self, name: &str) -> String {
        let mut out = String::new();
        out.push_str(&format!("# VectorVM golden snapshot: {name}\n"));
        out.push_str(
            "# Regenerate with -VVMUpdateGolden or vm.Tests.UpdateGolden 1 (see Tests/README.md)\n",
        );
        out.push_str(&format!(
            "OptimizerErrorFlags: 0x{:08x}\n",
            self.error_flags
        ));
        out.push_str(&format!("NumTempRegisters: {}\n", self.num_temp_registers));
        out.push_str(&format!(
            "NumConstsRemapped: {}\n",
            self.num_consts_remapped
        ));
        out.push_str(&format!(
            "NumInputsRemapped: {}\n",
            self.num_inputs_remapped
        ));
        out.push_str(&format!(
            "NumNoAdvanceInputs: {}\n",
            self.num_no_advance_inputs
        ));
        out.push_str(&format!("NumInputDataSets: {}\n", self.num_input_data_sets));
        out.push_str(&format!(
            "NumOutputsRemapped: {}\n",
            self.num_outputs_remapped
        ));
        out.push_str(&format!(
            "NumOutputInstructions: {}\n",
            self.num_output_instructions
        ));
        out.push_str(&format!("MaxOutputDataSet: {}\n", self.max_output_data_set));
        out.push_str(&format!(
            "NumExtFns: {} MaxExtFnRegisters: {} NumDummyRegsReq: {} MaxExtFnUsed: {}\n",
            self.num_ext_fns,
            self.max_ext_fn_registers,
            self.num_dummy_regs_req,
            self.max_ext_fn_used
        ));
        out.push_str(&format!("Flags: 0x{:08x}\n", self.flags));
        append_table_u16(&mut out, "ConstRemap", &self.const_remap);
        append_table_u16(&mut out, "InputRemapTable", &self.input_remap_table);
        append_table_u16(
            &mut out,
            "InputDataSetOffsets",
            &self.input_data_set_offsets,
        );
        append_table_u8(
            &mut out,
            "OutputRemapDataSetIdx",
            &self.output_remap_data_set_idx,
        );
        append_table_u16(
            &mut out,
            "OutputRemapDataType",
            &self.output_remap_data_type,
        );
        append_table_u16(&mut out, "OutputRemapDst", &self.output_remap_dst);
        out.push_str(&format!(
            "ExtFnTable ({}):",
            self.ext_fn_inputs_outputs.len()
        ));
        for (inputs, outputs) in &self.ext_fn_inputs_outputs {
            out.push_str(&format!(" {inputs}->{outputs}"));
        }
        out.push('\n');
        out.push_str(&self.human_readable);
        out.push_str(&format!(
            "Optimized bytecode ({} bytes)\n",
            self.optimized_bytecode.len()
        ));
        for (idx, byte) in self.optimized_bytecode.iter().enumerate() {
            out.push_str(&format!("{byte:02x}"));
            let end_of_line = (idx % 16) == 15 || idx + 1 == self.optimized_bytecode.len();
            out.push(if end_of_line { '\n' } else { ' ' });
        }
        out
    }

    /// Return true if the human-readable disassembly contains an instruction invoking `op`.
    pub fn contains_op(&self, op: EVectorVMOp) -> bool {
        let name = get_op_name(op);
        let needle = format!(" {name}(");
        let line_start = format!("| {name}(");
        self.human_readable.contains(&needle) || self.human_readable.contains(&line_start)
    }
}

/// Append a formatted u16 table line to a snapshot string.
fn append_table_u16(out: &mut String, label: &str, table: &[u16]) {
    out.push_str(&format!("{label} ({}):", table.len()));
    for &value in table {
        out.push_str(&format!(" {value}"));
    }
    out.push('\n');
}

/// Append a formatted u8 table line to a snapshot string.
fn append_table_u8(out: &mut String, label: &str, table: &[u8]) {
    out.push_str(&format!("{label} ({}):", table.len()));
    for &value in table {
        out.push_str(&format!(" {value}"));
    }
    out.push('\n');
}

/// Optimize compiler bytecode, format human-readable IR, freeze, and thaw runtime metadata.
pub fn optimize_program(program: &FTestProgram) -> FOptimizedProgram {
    let ext_fn_data: Vec<types::FVectorVMExtFunctionData> = program
        .external_functions
        .iter()
        .map(|f| types::FVectorVMExtFunctionData {
            function: None,
            num_inputs: f.num_inputs,
            num_outputs: f.num_outputs,
        })
        .collect();
    let mut opt_ctx = optimizer::alloc_optimizer_context();
    let error_flags = optimizer::optimize_vector_vm_script(
        &program.bytecode,
        &ext_fn_data,
        &mut opt_ctx,
        0,
        VVM_FLAG_OPT_SAVE_INTERMEDIATE_STATE,
    );
    let human_readable = optimizer::generate_human_readable_script(&opt_ctx).replace("\r\n", "\n");
    let context_data = bridge::freeze_optimizer_context(&opt_ctx).unwrap_or_default();
    optimizer::free_optimizer_context(&mut opt_ctx);

    let mut result = FOptimizedProgram {
        error_flags,
        human_readable,
        context_data,
        ..FOptimizedProgram::default()
    };
    if !result.context_data.is_empty() {
        let mut thawed = types::FVectorVMRuntimeContext::default();
        if bridge::thaw_runtime_context(&result.context_data, &mut thawed).is_ok() {
            result.num_temp_registers = thawed.num_temp_registers;
            result.num_consts_remapped = u32::from(thawed.num_consts_remapped);
            result.num_inputs_remapped = u32::from(thawed.num_inputs_remapped);
            result.num_no_advance_inputs = u32::from(thawed.num_no_advance_inputs);
            result.num_input_data_sets = u32::from(thawed.num_input_data_sets);
            result.num_outputs_remapped = u32::from(thawed.num_outputs_remapped);
            result.num_output_instructions = u32::from(thawed.num_output_instructions);
            result.max_output_data_set = thawed.max_output_data_set;
            result.num_ext_fns = thawed.num_ext_fns;
            result.max_ext_fn_registers = thawed.max_ext_fn_registers;
            result.num_dummy_regs_req = thawed.num_dummy_regs_req;
            result.max_ext_fn_used = thawed.max_ext_fn_used;
            result.flags = thawed.flags;
            result.optimized_bytecode = thawed.output_bytecode;
            result.const_remap = thawed.const_remap;
            result.input_remap_table = thawed.input_remap_table;
            result.input_data_set_offsets = thawed.input_data_set_offsets;
            result.output_remap_data_set_idx = thawed.output_remap_data_set_idx;
            result.output_remap_data_type = thawed.output_remap_data_type;
            result.output_remap_dst = thawed.output_remap_dst;
            result.ext_fn_inputs_outputs = thawed
                .ext_fn_table
                .iter()
                .map(|e| (e.num_inputs, e.num_outputs))
                .collect();
        }
    }
    result
}

/// Wrap one scalar test external function into a VM batch external function callback.
fn make_vm_external_function(func: FTestExternalFunction) -> FVMExternalFunction {
    Arc::new(move |ctx: &mut FVectorVMExternalFunctionContext| {
        let num_inputs = func.num_inputs.max(0) as usize;
        let num_outputs = func.num_outputs.max(0) as usize;
        let inputs: Vec<FVectorVMExternalRegister> =
            (0..num_inputs).map(|_| ctx.get_next_register()).collect();
        let outputs: Vec<FVectorVMExternalRegister> =
            (0..num_outputs).map(|_| ctx.get_next_register()).collect();
        let num_instances = ctx.get_num_instances();
        if let Some(counter) = &func.vm_instance_count {
            counter.fetch_add(num_instances as i32, Ordering::Relaxed);
        }
        let mut in_values = vec![0u32; num_inputs];
        let mut out_values = vec![0u32; num_outputs];
        const EARLY_OUTPUT_MARKER: u32 = 0xDEAD_BEEF;
        for instance in 0..num_instances {
            if func.writes_outputs_before_reading_inputs {
                for out_reg in &outputs {
                    out_reg.set_u32(instance, EARLY_OUTPUT_MARKER);
                }
            }
            for (idx, in_reg) in inputs.iter().enumerate() {
                in_values[idx] = in_reg.get_u32(instance);
            }
            (func.function)(&in_values, &mut out_values);
            for (idx, out_reg) in outputs.iter().enumerate() {
                out_reg.set_u32(instance, out_values[idx]);
            }
        }
    })
}

/// Owns an allocated VM state and executes test cases against it.
pub struct FVMInstance {
    max_output_data_set: u32,
    state: Option<Box<types::FVectorVMState>>,
    last_max_instances_per_chunk: u32,
    last_num_chunks: u32,
}

impl FVMInstance {
    /// Allocate VM state when optimization produced error-free verified context data.
    pub fn new(optimized: &FOptimizedProgram) -> Result<Self, String> {
        if optimized.error_flags != 0 {
            return Err(format!(
                "not running a program the optimizer reported errors for (0x{:08x})",
                optimized.error_flags
            ));
        }
        let state = if optimized.context_data.is_empty() {
            None
        } else {
            Some(runtime::alloc_vector_vm_state(
                &optimized.context_data,
                runtime::EContextDataVerification::Verify,
            )?)
        };
        Ok(Self {
            max_output_data_set: optimized.max_output_data_set,
            state,
            last_max_instances_per_chunk: 0,
            last_num_chunks: 0,
        })
    }

    /// Return true when an executable VM state was constructed.
    pub fn is_valid(&self) -> bool {
        self.state.is_some()
    }

    /// Return MaxInstancesPerChunk selected by the most recent execution.
    pub fn get_last_max_instances_per_chunk(&self) -> u32 {
        self.last_max_instances_per_chunk
    }

    /// Return chunk count used by the most recent execution.
    pub fn get_last_num_chunks(&self) -> u32 {
        self.last_num_chunks
    }

    /// Execute the test case for `num_instances` instances and capture sentinel-guarded outputs.
    pub fn execute(
        &mut self,
        test_case: &FTestCase,
        num_instances: usize,
    ) -> Result<FTestOutput, String> {
        let Some(state) = self.state.as_mut() else {
            return Err("execute called on an instance without a VM state".to_string());
        };
        let num_data_sets = test_case
            .inputs
            .len()
            .max(test_case.outputs.len())
            .max(self.max_output_data_set as usize)
            .max(test_case.ids.len());
        let padded_input = ((num_instances.max(1) + 3) & !3) + 4;
        let padded_output = num_instances * 2 + 64;
        let mut metas = build_exec_data_sets(test_case, num_data_sets, padded_input, padded_output);
        let ext_fns: Vec<FVMExternalFunction> = test_case
            .program
            .external_functions
            .iter()
            .cloned()
            .map(make_vm_external_function)
            .collect();
        let const_table = FVectorVMConstantTable::new(test_case.program.constants.clone());
        let const_tables = if test_case.program.constants.is_empty() {
            Vec::new()
        } else {
            vec![const_table]
        };
        let mut exec_ctx = types::FVectorVMExecContext {
            internal: types::FVectorVMExecInternal::default(),
            vvm_state: state.as_mut(),
            data_sets: &mut metas,
            ext_function_table: &ext_fns,
            user_ptr_table: &[],
            num_instances: num_instances as i32,
            constant_tables: &const_tables,
        };
        runtime::exec_vector_vm_state(&mut exec_ctx);
        let max_per_chunk = exec_ctx.internal.max_instances_per_chunk;
        self.last_max_instances_per_chunk = max_per_chunk;
        self.last_num_chunks = if max_per_chunk > 0 {
            (num_instances as u32).div_ceil(max_per_chunk)
        } else {
            0
        };
        Ok(extract_vm_output(
            test_case,
            &metas,
            num_instances,
            num_data_sets,
            self.max_output_data_set as usize,
        ))
    }
}

/// Construct padded `FDataSetMeta` buffers matching the UE 6 test harness.
fn build_exec_data_sets(
    test_case: &FTestCase,
    num_data_sets: usize,
    padded_input: usize,
    padded_output: usize,
) -> Vec<FDataSetMeta> {
    let mut metas = Vec::with_capacity(num_data_sets);
    for ds_idx in 0..num_data_sets {
        let mut in_regs = Vec::new();
        let mut num_in_floats = 0u32;
        let mut num_in_ints = 0u32;
        if let Some(ds_in) = test_case.inputs.get(ds_idx) {
            num_in_floats = ds_in.floats.len() as u32;
            num_in_ints = ds_in.ints.len() as u32;
            for col in &ds_in.floats {
                let mut padded = vec![0u32; padded_input];
                let count = col.len().min(padded_input);
                padded[..count].copy_from_slice(&col[..count]);
                in_regs.push(padded);
            }
            for col in &ds_in.ints {
                let mut padded = vec![0u32; padded_input];
                let count = col.len().min(padded_input);
                padded[..count].copy_from_slice(&col[..count]);
                in_regs.push(padded);
            }
            for col in &ds_in.halfs {
                let mut padded = vec![0u32; padded_input];
                for (i, &h) in col.iter().take(padded_input).enumerate() {
                    padded[i] = u32::from(h);
                }
                in_regs.push(padded);
            }
        }
        let layout = test_case.outputs.get(ds_idx).copied().unwrap_or_default();
        let mut out_regs =
            Vec::with_capacity(layout.num_floats + layout.num_ints + layout.num_halfs);
        for _ in 0..layout.num_floats + layout.num_ints {
            out_regs.push(vec![OUTPUT_SENTINEL; padded_output]);
        }
        for _ in 0..layout.num_halfs {
            out_regs.push(vec![u32::from(HALF_OUTPUT_SENTINEL); padded_output * 2]);
        }
        let mut meta = FDataSetMeta::new(
            in_regs,
            out_regs,
            [0, num_in_floats, num_in_floats + num_in_ints],
            [
                0,
                layout.num_floats as u32,
                (layout.num_floats + layout.num_ints) as u32,
            ],
        );
        if let Some(ids) = test_case.ids.get(ds_idx)
            && ids.enabled
        {
            meta.id_tables = Some(FDataSetIDTables {
                id_table: ids.id_table.clone(),
                free_id_table: ids.free_id_table.clone(),
                spawned_ids_table: ids.spawned_ids_table.clone(),
                num_free_ids: ids.num_free_ids,
                num_spawned_ids: ids.num_spawned_ids,
                max_used_id: ids.max_used_id,
                id_acquire_tag: ids.id_acquire_tag,
            });
        }
        metas.push(meta);
    }
    metas
}

/// Read back typed output buffers and ID tables from executed `FDataSetMeta` entries.
fn extract_vm_output(
    test_case: &FTestCase,
    metas: &[FDataSetMeta],
    num_instances: usize,
    num_data_sets: usize,
    max_output_data_set: usize,
) -> FTestOutput {
    let mut result = FTestOutput {
        data_sets: vec![FDataSetBuffers::default(); num_data_sets],
        num_output_instances: vec![0; num_data_sets],
        num_instances,
        ids: vec![FIDTables::default(); num_data_sets],
    };
    for (ds_idx, meta) in metas.iter().enumerate() {
        let layout = test_case.outputs.get(ds_idx).copied().unwrap_or_default();
        let mut offset = 0usize;
        let out_ds = &mut result.data_sets[ds_idx];
        for _ in 0..layout.num_floats {
            out_ds.floats.push(meta.output_registers[offset].clone());
            offset += 1;
        }
        for _ in 0..layout.num_ints {
            out_ds.ints.push(meta.output_registers[offset].clone());
            offset += 1;
        }
        for _ in 0..layout.num_halfs {
            let halfs = meta.output_registers[offset]
                .iter()
                .map(|&v| v as u16)
                .collect();
            out_ds.halfs.push(halfs);
            offset += 1;
        }
        if ds_idx < max_output_data_set {
            result.num_output_instances[ds_idx] = (meta.data_set_access_index + 1).max(0) as usize;
        }
        if let Some(id_src) = &meta.id_tables {
            let enabled = test_case.ids.get(ds_idx).is_some_and(|i| i.enabled);
            result.ids[ds_idx] = FIDTables {
                enabled,
                id_table: id_src.id_table.clone(),
                free_id_table: id_src.free_id_table.clone(),
                spawned_ids_table: id_src.spawned_ids_table.clone(),
                num_free_ids: id_src.num_free_ids,
                num_spawned_ids: id_src.num_spawned_ids,
                max_used_id: id_src.max_used_id,
                id_acquire_tag: id_src.id_acquire_tag,
            };
        }
    }
    result
}

/// Compute ULP distance between two finite floats of the same sign (`i64::MAX` for opposite signs).
pub fn get_ulp_distance(expected_bits: u32, actual_bits: u32) -> i64 {
    if ((expected_bits ^ actual_bits) & 0x8000_0000) != 0 {
        return if ((expected_bits | actual_bits) & 0x7FFF_FFFF) == 0 {
            0
        } else {
            i64::MAX
        };
    }
    let e_mag = i64::from(expected_bits & 0x7FFF_FFFF);
    let a_mag = i64::from(actual_bits & 0x7FFF_FFFF);
    (e_mag - a_mag).abs()
}

/// Compare two IEEE-754 float bit patterns under the specified tolerance.
pub fn floats_match(expected_bits: u32, actual_bits: u32, tolerance: FFloatTolerance) -> bool {
    if expected_bits == actual_bits {
        return true;
    }
    let expected = f32::from_bits(expected_bits);
    let actual = f32::from_bits(actual_bits);
    if expected.is_nan() && actual.is_nan() {
        return true;
    }
    if expected.is_nan() || actual.is_nan() || !expected.is_finite() || !actual.is_finite() {
        return false;
    }
    if tolerance.max_abs_error > 0.0 && (expected - actual).abs() <= tolerance.max_abs_error {
        return true;
    }
    tolerance.max_ulps > 0 && get_ulp_distance(expected_bits, actual_bits) <= tolerance.max_ulps
}

/// First output element the VM may never write past.
fn get_output_write_limit(num_instances: usize) -> usize {
    (num_instances + 3) & !3
}

/// Compare expected vs actual columns element-by-element up to `count`.
fn compare_columns_u32(
    expected: &[Vec<u32>],
    actual: &[Vec<u32>],
    count: usize,
    type_name: &str,
    data_set_idx: usize,
    report: &mut String,
    match_fn: &mut dyn FnMut(u32, u32) -> bool,
) -> usize {
    if expected.len() != actual.len() {
        report.push_str(&format!(
            "  ds{data_set_idx} {type_name}: {} columns expected, {} produced\n",
            expected.len(),
            actual.len()
        ));
        return 1;
    }
    let mut mismatches = 0usize;
    for col in 0..expected.len() {
        for elem in 0..count {
            let e = expected[col][elem];
            let a = actual[col][elem];
            if !match_fn(e, a) {
                if mismatches < MAX_REPORTED_MISMATCHES {
                    report.push_str(&format!(
                        "  ds{data_set_idx} {type_name}[{col}][{elem}]: expected 0x{e:08x} ({}) got 0x{a:08x} ({})\n",
                        f32::from_bits(e),
                        f32::from_bits(a)
                    ));
                }
                mismatches += 1;
            }
        }
    }
    mismatches
}

/// Verify that no element at or past `limit` overwrote its sentinel.
fn check_no_overrun_u32(
    columns: &[Vec<u32>],
    limit: usize,
    sentinel: u32,
    type_name: &str,
    data_set_idx: usize,
    report: &mut String,
) -> usize {
    let mut overruns = 0usize;
    for (col_idx, col) in columns.iter().enumerate() {
        for (elem, &val) in col.iter().enumerate().skip(limit) {
            if val != sentinel {
                if overruns < MAX_REPORTED_MISMATCHES {
                    report.push_str(&format!(
                        "  ds{data_set_idx} {type_name}[{col_idx}][{elem}]: written past the write limit {limit} (0x{val:08x})\n"
                    ));
                }
                overruns += 1;
            }
        }
    }
    overruns
}

/// Compare two ranges of persistent-ID table entries.
fn compare_id_range(
    what: &str,
    expected: &[i32],
    actual: &[i32],
    begin: usize,
    end: usize,
    data_set_idx: usize,
    report: &mut String,
) -> usize {
    if expected.len() != actual.len() {
        report.push_str(&format!(
            "  ds{data_set_idx} {what}: expected {} entries got {}\n",
            expected.len(),
            actual.len()
        ));
        return 1;
    }
    let mut mismatches = 0usize;
    let clamped_end = end.min(expected.len());
    for idx in begin..clamped_end {
        if expected[idx] != actual[idx] {
            if mismatches < MAX_REPORTED_MISMATCHES {
                report.push_str(&format!(
                    "  ds{data_set_idx} {what}[{idx}]: expected {} got {}\n",
                    expected[idx], actual[idx]
                ));
            }
            mismatches += 1;
        }
    }
    mismatches
}

/// Compare persistent-ID state between expected reference and VM output.
fn compare_id_tables(
    expected: &FIDTables,
    actual: &FIDTables,
    data_set_idx: usize,
    compare_max_used_id: bool,
    report: &mut String,
) -> usize {
    let mut mismatches = 0usize;
    let mut check_val = |what: &str, e: i32, a: i32| {
        if e != a {
            report.push_str(&format!(
                "  ds{data_set_idx} {what}: expected {e} got {a}\n"
            ));
            mismatches += 1;
        }
    };
    check_val("NumFreeIDs", expected.num_free_ids, actual.num_free_ids);
    check_val(
        "NumSpawnedIDs",
        expected.num_spawned_ids,
        actual.num_spawned_ids,
    );
    if compare_max_used_id {
        check_val("MaxUsedID", expected.max_used_id, actual.max_used_id);
    }
    mismatches += compare_id_range(
        "IDTable",
        &expected.id_table,
        &actual.id_table,
        0,
        expected.id_table.len(),
        data_set_idx,
        report,
    );
    mismatches += compare_id_range(
        "SpawnedIDsTable",
        &expected.spawned_ids_table,
        &actual.spawned_ids_table,
        0,
        expected.spawned_ids_table.len(),
        data_set_idx,
        report,
    );
    let capacity = expected.free_id_table.len();
    let spawn_begin = capacity.saturating_sub(expected.num_spawned_ids.max(0) as usize);
    mismatches += compare_id_range(
        "FreeIDTable",
        &expected.free_id_table,
        &actual.free_id_table,
        0,
        spawn_begin,
        data_set_idx,
        report,
    );
    if actual.free_id_table.len() == capacity && spawn_begin <= capacity {
        let mut expected_spawned = expected.free_id_table[spawn_begin..].to_vec();
        let mut actual_spawned = actual.free_id_table[spawn_begin..].to_vec();
        expected_spawned.sort_unstable();
        actual_spawned.sort_unstable();
        mismatches += compare_id_range(
            "FreeIDTable spawned region (sorted)",
            &expected_spawned,
            &actual_spawned,
            0,
            expected_spawned.len(),
            data_set_idx,
            report,
        );
    }
    mismatches
}

/// Compare full outputs, sentinels, and ID tables across all data sets.
pub fn compare_outputs(
    test_case: &FTestCase,
    expected: &FTestOutput,
    actual: &FTestOutput,
    tolerance: FFloatTolerance,
    context: &str,
    compare_max_used_id: bool,
    mut out_stats: Option<&mut FFloatErrorStats>,
) -> Result<(), String> {
    let mut report = String::new();
    let mut mismatches = 0usize;
    for ds_idx in 0..test_case.outputs.len() {
        let exp_count = expected
            .num_output_instances
            .get(ds_idx)
            .copied()
            .unwrap_or(0);
        let act_count = actual
            .num_output_instances
            .get(ds_idx)
            .copied()
            .unwrap_or(0);
        if exp_count != act_count {
            report.push_str(&format!(
                "  ds{ds_idx}: expected {exp_count} output instances, got {act_count}\n"
            ));
            mismatches += 1;
            continue;
        }
        let e = &expected.data_sets[ds_idx];
        let a = &actual.data_sets[ds_idx];
        mismatches += compare_columns_u32(
            &e.floats,
            &a.floats,
            exp_count,
            "float",
            ds_idx,
            &mut report,
            &mut |x, y| {
                if let Some(stats) = out_stats.as_deref_mut() {
                    stats.add(x, y);
                }
                floats_match(x, y, tolerance)
            },
        );
        mismatches += compare_columns_u32(
            &e.ints,
            &a.ints,
            exp_count,
            "int",
            ds_idx,
            &mut report,
            &mut |x, y| x == y,
        );
        let e_halfs: Vec<Vec<u32>> = e
            .halfs
            .iter()
            .map(|c| c.iter().map(|&h| u32::from(h)).collect())
            .collect();
        let a_halfs: Vec<Vec<u32>> = a
            .halfs
            .iter()
            .map(|c| c.iter().map(|&h| u32::from(h)).collect())
            .collect();
        mismatches += compare_columns_u32(
            &e_halfs,
            &a_halfs,
            exp_count,
            "half",
            ds_idx,
            &mut report,
            &mut |x, y| x == y,
        );
        let write_limit = get_output_write_limit(actual.num_instances);
        mismatches += check_no_overrun_u32(
            &a.floats,
            write_limit,
            OUTPUT_SENTINEL,
            "float",
            ds_idx,
            &mut report,
        );
        mismatches += check_no_overrun_u32(
            &a.ints,
            write_limit,
            OUTPUT_SENTINEL,
            "int",
            ds_idx,
            &mut report,
        );
        mismatches += check_no_overrun_u32(
            &a_halfs,
            write_limit,
            u32::from(HALF_OUTPUT_SENTINEL),
            "half",
            ds_idx,
            &mut report,
        );
    }
    for (ds_idx, id_cfg) in test_case.ids.iter().enumerate() {
        if !id_cfg.enabled {
            continue;
        }
        let (Some(exp_ids), Some(act_ids)) = (expected.ids.get(ds_idx), actual.ids.get(ds_idx))
        else {
            report.push_str(&format!("  ds{ds_idx}: ID tables missing from a result\n"));
            mismatches += 1;
            continue;
        };
        mismatches += compare_id_tables(exp_ids, act_ids, ds_idx, compare_max_used_id, &mut report);
    }
    if mismatches > 0 {
        return Err(format!("{context}: {mismatches} mismatches\n{report}"));
    }
    Ok(())
}

/// Run the scalar reference interpreter and a fresh VM state, compare outputs, and return chunk capacity.
pub fn run_and_compare(
    test_case: &FTestCase,
    optimized: &FOptimizedProgram,
    num_instances: usize,
    tolerance: FFloatTolerance,
    compare_max_used_id: bool,
    out_stats: Option<&mut FFloatErrorStats>,
) -> Result<u32, String> {
    let ctx = format!("{}, NumInstances={num_instances}", test_case.program.name);
    let expected = FReferenceInterpreter::run(test_case, num_instances)
        .map_err(|err| format!("{ctx}: reference failed: {err}"))?;
    let mut instance = FVMInstance::new(optimized)?;
    let actual = instance.execute(test_case, num_instances)?;
    compare_outputs(
        test_case,
        &expected,
        &actual,
        tolerance,
        &ctx,
        compare_max_used_id,
        out_stats,
    )?;
    Ok(instance.get_last_max_instances_per_chunk())
}

/// Return MaxInstancesPerChunk picked by the runtime for `num_instances`.
pub fn get_max_instances_per_chunk(
    test_case: &FTestCase,
    optimized: &FOptimizedProgram,
    num_instances: usize,
) -> Result<u32, String> {
    if num_instances == 0 {
        return Ok(0);
    }
    let mut instance = FVMInstance::new(optimized)?;
    let _ = instance.execute(test_case, num_instances)?;
    Ok(instance.get_last_max_instances_per_chunk())
}

/// Return the free ID table allocation capacity for at least `min_capacity` entries.
pub fn get_free_id_table_capacity(min_capacity: usize) -> usize {
    min_capacity
}

/// Bijective persistent-ID generator for `[0, id_space)` where `id_space` is a power of two.
pub fn make_unique_id(instance: usize, id_space: usize) -> i32 {
    let space = id_space.max(1).next_power_of_two();
    ((instance.wrapping_mul(40503).wrapping_add(12345)) & (space - 1)) as i32
}

/// Construct initial persistent-ID tables filled with UE 6 test harness sentinels.
pub fn make_id_tables(
    num_free_ids: usize,
    min_capacity: usize,
    initial_max_used_id: i32,
    id_space: usize,
) -> FIDTables {
    let space = id_space.max(1).next_power_of_two();
    let capacity = get_free_id_table_capacity(min_capacity.max(num_free_ids));
    let mut free_id_table = vec![-3i32; capacity];
    for (idx, slot) in free_id_table.iter_mut().take(num_free_ids).enumerate() {
        *slot = ((idx * 7 + 3) & (space - 1)) as i32;
    }
    FIDTables {
        enabled: true,
        id_table: vec![-2i32; space],
        free_id_table,
        spawned_ids_table: vec![-4i32; 3],
        num_free_ids: num_free_ids as i32,
        num_spawned_ids: 0,
        max_used_id: initial_max_used_id,
        id_acquire_tag: 77,
    }
}

/// Binary-search the largest instance count that executes in a single chunk.
pub fn find_single_chunk_capacity(
    test_case: &FTestCase,
    optimized: &FOptimizedProgram,
    upper_bound: usize,
) -> Result<usize, String> {
    let mut instance = FVMInstance::new(optimized)?;
    let mut is_single = |count: usize| -> Result<bool, String> {
        let _ = instance.execute(test_case, count)?;
        Ok(instance.get_last_num_chunks() == 1)
    };
    if !is_single(1)? || is_single(upper_bound)? {
        return Ok(0);
    }
    let mut low = 1usize;
    let mut high = upper_bound;
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if is_single(mid)? {
            low = mid;
        } else {
            high = mid;
        }
    }
    Ok(low)
}

/// Compute deduplicated, sorted chunk boundary counts `{1,3,4,5,7,8,C-1,C,C+1,3C+2}`.
pub fn get_chunk_boundary_instance_counts(single_chunk_capacity: usize) -> Vec<usize> {
    let c = single_chunk_capacity;
    let mut set = BTreeSet::new();
    for count in [1, 3, 4, 5, 7, 8, c.saturating_sub(1), c, c + 1, 3 * c + 2] {
        if count > 0 {
            set.insert(count);
        }
    }
    set.into_iter().collect()
}

/// Resolve the UE 6 VectorVM golden directory when `UE_ENGINE_DIR` is configured.
pub fn resolve_golden_dir() -> Result<Option<PathBuf>, String> {
    let Some(engine_root) = env::var_os("UE_ENGINE_DIR") else {
        return Ok(None);
    };
    let engine = Path::new(&engine_root);
    let source = engine.join("Source");
    let source_root = if source.is_dir() {
        source
    } else {
        engine.join("Engine").join("Source")
    };
    let dir = source_root.join("Runtime/VectorVM/Private/Tests/Golden");
    if !dir.is_dir() {
        return Err(format!(
            "UE_ENGINE_DIR does not contain VectorVM Golden data at {}",
            dir.display()
        ));
    }
    Ok(Some(dir))
}

/// Compare an optimized program snapshot against `<GoldenDir>/<name>.txt` when configured.
pub fn maybe_check_golden(
    name: &str,
    optimized: &FOptimizedProgram,
    checked: &mut BTreeSet<String>,
) -> Result<(), String> {
    maybe_check_golden_text(name, &optimized.make_snapshot(name), checked)
}

/// Compare snapshot text against `<GoldenDir>/<name>.txt` when `UE_ENGINE_DIR` is configured.
pub fn maybe_check_golden_text(
    name: &str,
    actual: &str,
    checked: &mut BTreeSet<String>,
) -> Result<(), String> {
    checked.insert(name.to_string());
    let Some(dir) = resolve_golden_dir()? else {
        return Ok(());
    };
    let path = dir.join(format!("{name}.txt"));
    let expected = fs::read_to_string(&path)
        .map_err(|err| format!("failed to read golden {}: {err}", path.display()))?
        .replace("\r\n", "\n");
    if expected != actual {
        let exp_lines: Vec<&str> = expected.split('\n').collect();
        let act_lines: Vec<&str> = actual.split('\n').collect();
        let mut line = 0usize;
        while line < exp_lines.len() && line < act_lines.len() && exp_lines[line] == act_lines[line]
        {
            line += 1;
        }
        let exp_line = exp_lines.get(line).copied().unwrap_or("<end of file>");
        let act_line = act_lines.get(line).copied().unwrap_or("<end of file>");
        return Err(format!(
            "golden {name} differs at line {}\n  expected: {exp_line}\n  actual:   {act_line}",
            line + 1
        ));
    }
    Ok(())
}
