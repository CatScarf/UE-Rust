use super::vector_vm_harness;
use super::vector_vm_reference;
use crate::vvm_assembler::{FAssembler, constant, reg};
use crate::vvm_test_values::{EValueKind, make_column};
use niagara::vector_vm::{EVectorVMOp, bridge, op_from_u8, optimized_program, types};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

const G_PROBE_INSTANCES: usize = 32768;
const G_NUM_LIVE_TEMPS: usize = 48;
const G_NO_LIVE_TEMPS_MAX: usize = 1000;
const G_NO_LIVE_TEMPS_COUNTS: [usize; 6] = [1, 3, 4, 5, 37, G_NO_LIVE_TEMPS_MAX];
const G_KEEP_ALL_BITS: u32 = 0xFFFF_FFFF;
const G_KILL_ALL_BITS: u32 = 0;

#[derive(Clone, Copy)]
struct ChunkFlags(u8);

impl ChunkFlags {
    const NONE: Self = Self(0);
    const KILL_FROM_INPUT: Self = Self(1 << 0);
    const EXEC_INDEX: Self = Self(1 << 1);
    const SECOND_DATA_SET: Self = Self(1 << 2);
    const UPDATE_ID: Self = Self(1 << 3);
    const ACQUIRE_ID: Self = Self(1 << 4);

    /// Return true when all bits of `flag` are set.
    fn has(self, flag: Self) -> bool {
        (self.0 & flag.0) != 0
    }

    /// Combine two chunk program flag masks.
    fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Build a heavy live-temp stress case whose register footprint forces small chunks.
fn make_many_temps_case(
    name: &str,
    flags: ChunkFlags,
    num_instances: usize,
) -> vector_vm_reference::FTestCase {
    let mut constants = vec![G_KEEP_ALL_BITS];
    let mut asm = FAssembler::new();
    let mut ds_in = vector_vm_reference::FDataSetBuffers::default();
    ds_in
        .floats
        .push(make_column(EValueKind::Float, 0, num_instances as i32));
    ds_in
        .floats
        .push(make_column(EValueKind::Float, 1, num_instances as i32));
    asm.input(EVectorVMOp::inputdata_float, 0, 0, 0);
    asm.input(EVectorVMOp::inputdata_float, 0, 1, 1);

    let keep = if flags.has(ChunkFlags::KILL_FROM_INPUT) {
        let col_idx = ds_in.ints.len() as u16;
        asm.input(EVectorVMOp::inputdata_int32, 0, col_idx, 2);
        ds_in
            .ints
            .push(make_column(EValueKind::Bool, 2, num_instances as i32));
        reg(2)
    } else {
        constant(0)
    };

    const ID_INDEX_REG: u16 = 3;
    const ID_TAG_REG: u16 = 4;
    if flags.has(ChunkFlags::UPDATE_ID) {
        let id_col_idx = ds_in.ints.len() as u16;
        asm.input(EVectorVMOp::inputdata_int32, 0, id_col_idx, ID_INDEX_REG);
        let id_col: Vec<u32> = (0..num_instances)
            .map(|inst| {
                vector_vm_harness::make_unique_id(inst, vector_vm_harness::G_ID_SPACE) as u32
            })
            .collect();
        ds_in.ints.push(id_col);
        let tag_col_idx = ds_in.ints.len() as u16;
        asm.input(EVectorVMOp::inputdata_int32, 0, tag_col_idx, ID_TAG_REG);
        ds_in
            .ints
            .push(make_column(EValueKind::Int, 4, num_instances as i32));
    }

    const FIRST_TEMP: u16 = 10;
    const FIRST_PARTIAL_SUM: u16 = 100;
    const SUM_REG: u16 = FIRST_PARTIAL_SUM + G_NUM_LIVE_TEMPS as u16 - 2;
    const FIRST_OUT: u16 = 200;
    for temp in 0..G_NUM_LIVE_TEMPS {
        constants.push(vector_vm_reference::as_bits(0.25 * (temp + 1) as f32));
        let scale = constant((constants.len() - 1) as u16);
        constants.push(vector_vm_reference::as_bits(temp as f32 - 7.5));
        let bias = constant((constants.len() - 1) as u16);
        asm.op(
            EVectorVMOp::mad,
            &[reg(0), scale, bias],
            FIRST_TEMP + temp as u16,
        );
    }
    asm.op(
        EVectorVMOp::add,
        &[reg(FIRST_TEMP), reg(FIRST_TEMP + 1)],
        FIRST_PARTIAL_SUM,
    );
    for temp in 2..G_NUM_LIVE_TEMPS {
        asm.op(
            EVectorVMOp::add,
            &[
                reg(FIRST_PARTIAL_SUM + temp as u16 - 2),
                reg(FIRST_TEMP + temp as u16),
            ],
            FIRST_PARTIAL_SUM + temp as u16 - 1,
        );
    }
    for temp in 0..G_NUM_LIVE_TEMPS {
        let product = FIRST_OUT + (2 * temp) as u16;
        asm.op(
            EVectorVMOp::mad,
            &[reg(FIRST_TEMP + temp as u16), reg(SUM_REG), reg(1)],
            product,
        );
        if temp > 0 {
            let prev = if temp == 1 { FIRST_OUT } else { product - 1 };
            asm.op(EVectorVMOp::add, &[reg(prev), reg(product)], product + 1);
        }
    }
    const SECOND_SUM_REG: u16 = FIRST_OUT + (2 * G_NUM_LIVE_TEMPS - 1) as u16;
    const INDEX_REG: u16 = 400;
    asm.acquire_index(0, keep, INDEX_REG);

    let mut outputs = vec![
        vector_vm_reference::FOutputLayout::default();
        if flags.has(ChunkFlags::SECOND_DATA_SET) {
            2
        } else {
            1
        }
    ];
    asm.output(
        EVectorVMOp::outputdata_float,
        0,
        INDEX_REG,
        reg(SECOND_SUM_REG),
        0,
    );
    asm.output(EVectorVMOp::outputdata_float, 0, INDEX_REG, reg(SUM_REG), 1);
    outputs[0].num_floats = 2;

    if flags.has(ChunkFlags::EXEC_INDEX) {
        asm.exec_index(60);
        asm.output(
            EVectorVMOp::outputdata_int32,
            0,
            INDEX_REG,
            reg(60),
            outputs[0].num_ints as u16,
        );
        outputs[0].num_ints += 1;
    }

    let mut ids = Vec::new();
    if flags.has(ChunkFlags::UPDATE_ID) {
        asm.update_id(0, ID_INDEX_REG, ID_TAG_REG);
        ids.push(vector_vm_harness::make_id_tables(
            5,
            num_instances + 64,
            7,
            vector_vm_harness::G_ID_SPACE,
        ));
    }
    if flags.has(ChunkFlags::ACQUIRE_ID) {
        const ACQ_ID_REG: u16 = 63;
        const ACQ_TAG_REG: u16 = 64;
        asm.acquire_id(0, ACQ_ID_REG, ACQ_TAG_REG);
        asm.output(
            EVectorVMOp::outputdata_int32,
            0,
            INDEX_REG,
            reg(ACQ_ID_REG),
            outputs[0].num_ints as u16,
        );
        outputs[0].num_ints += 1;
        asm.output(
            EVectorVMOp::outputdata_int32,
            0,
            INDEX_REG,
            reg(ACQ_TAG_REG),
            outputs[0].num_ints as u16,
        );
        outputs[0].num_ints += 1;
        ids.push(vector_vm_harness::make_id_tables(
            num_instances,
            2 * num_instances + 64,
            -1,
            vector_vm_harness::G_ID_SPACE,
        ));
    }
    if flags.has(ChunkFlags::SECOND_DATA_SET) {
        constants.push(vector_vm_reference::as_bits(0.0));
        asm.op(
            EVectorVMOp::cmplt,
            &[reg(1), constant((constants.len() - 1) as u16)],
            61,
        );
        asm.acquire_index(1, reg(61), 62);
        asm.output(EVectorVMOp::outputdata_float, 1, 62, reg(1), 0);
        asm.output(EVectorVMOp::outputdata_float, 1, 62, reg(SUM_REG), 1);
        outputs[1].num_floats = 2;
    }
    asm.done();
    vector_vm_reference::FTestCase {
        program: vector_vm_reference::FTestProgram {
            name: name.to_string(),
            bytecode: asm.get_bytecode().to_vec(),
            constants,
            external_functions: Vec::new(),
        },
        inputs: vec![ds_in],
        outputs,
        ids,
    }
}

/// Find single-chunk capacity and assert it fits within probe bounds.
fn find_chunk_capacity(
    case: &vector_vm_reference::FTestCase,
    optimized: &vector_vm_harness::FOptimizedProgram,
    max_count: fn(usize) -> usize,
) -> Result<usize, String> {
    let capacity =
        vector_vm_harness::find_single_chunk_capacity(case, optimized, G_PROBE_INSTANCES)?;
    if capacity <= 8 || max_count(capacity) > G_PROBE_INSTANCES {
        return Err(format!(
            "{}: invalid single-chunk capacity {capacity} (num_temps={})",
            case.program.name, optimized.num_temp_registers
        ));
    }
    Ok(capacity)
}

/// Verify chunk count class against single-chunk capacity `capacity`.
fn check_chunk_count(
    num_instances: usize,
    capacity: usize,
    max_per_chunk: u32,
) -> Result<(), String> {
    if max_per_chunk == 0 {
        return Err(format!("NumInstances={num_instances}: max_per_chunk == 0"));
    }
    let num_chunks = (num_instances as u32).div_ceil(max_per_chunk);
    let ok = if num_instances <= capacity {
        num_chunks == 1
    } else if num_instances >= 3 * capacity {
        num_chunks >= 3
    } else {
        num_chunks >= 2
    };
    if !ok {
        return Err(format!(
            "unexpected chunk count {num_chunks} for NumInstances={num_instances}, capacity={capacity}"
        ));
    }
    Ok(())
}

/// Run at boundary instance count and check chunking threshold.
fn run_at_boundary(
    case: &vector_vm_reference::FTestCase,
    optimized: &vector_vm_harness::FOptimizedProgram,
    num_instances: usize,
    capacity: usize,
    compare_max_used_id: bool,
) -> Result<(), String> {
    let max_per_chunk = vector_vm_harness::run_and_compare(
        case,
        optimized,
        num_instances,
        vector_vm_harness::G_FEW_ULPS_TOLERANCE,
        compare_max_used_id,
        None,
    )?;
    check_chunk_count(num_instances, capacity, max_per_chunk)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EChunkKeepPattern {
    KillAll,
    Alternating,
    KeepLastThreeOfEachChunk,
    KeepOddChunks,
    KeepAll,
}

const ALL_CHUNK_KEEP_PATTERNS: [EChunkKeepPattern; 5] = [
    EChunkKeepPattern::KillAll,
    EChunkKeepPattern::Alternating,
    EChunkKeepPattern::KeepLastThreeOfEachChunk,
    EChunkKeepPattern::KeepOddChunks,
    EChunkKeepPattern::KeepAll,
];

/// Return true when kept lanes form a prefix of every chunk.
fn is_chunk_prefix_pattern(pattern: EChunkKeepPattern) -> bool {
    matches!(
        pattern,
        EChunkKeepPattern::KillAll | EChunkKeepPattern::KeepAll
    )
}

/// Fill keep mask buffer according to a chunk-aware pattern.
fn fill_chunk_keep_pattern(
    keep: &mut [u32],
    pattern: EChunkKeepPattern,
    num_instances: usize,
    chunk_size: usize,
) {
    let period = chunk_size.max(1);
    for (idx, slot) in keep.iter_mut().take(num_instances).enumerate() {
        let keep_lane = match pattern {
            EChunkKeepPattern::KillAll => false,
            EChunkKeepPattern::Alternating => (idx & 1) == 0,
            EChunkKeepPattern::KeepLastThreeOfEachChunk => {
                let chunk_end = ((idx / period + 1) * period).min(num_instances);
                idx + 3 >= chunk_end
            }
            EChunkKeepPattern::KeepOddChunks => ((idx / period) & 1) != 0,
            EChunkKeepPattern::KeepAll => true,
        };
        *slot = if keep_lane { 0xFFFF_FFFF } else { 0 };
    }
}

/// Run all specified keep patterns across boundary counts.
fn run_chunk_keep_patterns(
    case: &mut vector_vm_reference::FTestCase,
    optimized: &vector_vm_harness::FOptimizedProgram,
    patterns: &[EChunkKeepPattern],
    counts: &[usize],
    capacity: usize,
    only_prefix_max_used_id: bool,
) -> Result<(), String> {
    for &pattern in patterns {
        for &num_instances in counts {
            let chunk_size =
                vector_vm_harness::get_max_instances_per_chunk(case, optimized, num_instances)?
                    as usize;
            fill_chunk_keep_pattern(
                &mut case.inputs[0].ints[0],
                pattern,
                num_instances,
                chunk_size,
            );
            let cmp_max = !only_prefix_max_used_id || is_chunk_prefix_pattern(pattern);
            run_at_boundary(case, optimized, num_instances, capacity, cmp_max)?;
        }
    }
    Ok(())
}

/// Execute all VectorVM chunking boundary, state reuse, ID, and golden snapshot checks.
pub fn run_chunking_tests(checked: &mut BTreeSet<String>) -> Result<(), String> {
    // Boundary counts + size independence on many_temps.
    let case = make_many_temps_case("many_temps", ChunkFlags::NONE, G_PROBE_INSTANCES);
    let optimized = vector_vm_harness::optimize_program(&case.program);
    if optimized.error_flags != 0 || optimized.num_temp_registers < G_NUM_LIVE_TEMPS as u32 {
        return Err("many_temps failed optimization or spilled temp count".to_string());
    }
    vector_vm_harness::maybe_check_golden("Chunking/many_temps", &optimized, checked)?;
    let cap = find_chunk_capacity(&case, &optimized, |c| 3 * c + 2)?;
    for count in vector_vm_harness::get_chunk_boundary_instance_counts(cap) {
        run_at_boundary(&case, &optimized, count, cap, true)?;
    }

    // Size independence: single-chunk vs >=3-chunk outputs match bit-for-bit.
    let small = cap;
    let large = 3 * cap + 2;
    let mut inst_s = vector_vm_harness::FVMInstance::new(&optimized)?;
    let small_out = inst_s.execute(&case, small)?;
    let mut inst_l = vector_vm_harness::FVMInstance::new(&optimized)?;
    let large_out = inst_l.execute(&case, large)?;
    if inst_s.get_last_num_chunks() != 1 || inst_l.get_last_num_chunks() < 3 {
        return Err("Chunking size independence failed chunk counts".to_string());
    }
    for (col_idx, col) in small_out.data_sets[0].floats.iter().enumerate() {
        if col[..small] != large_out.data_sets[0].floats[col_idx][..small] {
            return Err("Chunking size independence mismatched outputs".to_string());
        }
    }

    run_chunking_reuse_and_zero_tests(&optimized_kill_case(checked)?, checked)?;
    run_chunking_exec_index_and_datasets(checked)?;
    run_chunking_id_tests(checked)
}

/// Build and verify golden snapshot and capacity for `many_temps_kill`.
fn optimized_kill_case(
    checked: &mut BTreeSet<String>,
) -> Result<
    (
        vector_vm_reference::FTestCase,
        vector_vm_harness::FOptimizedProgram,
        usize,
    ),
    String,
> {
    let case = make_many_temps_case(
        "many_temps_kill",
        ChunkFlags::KILL_FROM_INPUT,
        G_PROBE_INSTANCES,
    );
    let opt = vector_vm_harness::optimize_program(&case.program);
    if opt.error_flags != 0 {
        return Err("many_temps_kill optimization error".to_string());
    }
    vector_vm_harness::maybe_check_golden("Chunking/many_temps_kill", &opt, checked)?;
    let cap = find_chunk_capacity(&case, &opt, |c| 3 * c + 2)?;
    Ok((case, opt, cap))
}

/// Exercise VM state reuse, zero-instance runs, and all keep patterns.
fn run_chunking_reuse_and_zero_tests(
    kill: &(
        vector_vm_reference::FTestCase,
        vector_vm_harness::FOptimizedProgram,
        usize,
    ),
    _checked: &mut BTreeSet<String>,
) -> Result<(), String> {
    let (base_case, opt, c) = kill;
    let c = *c;
    let sequence = [
        5,
        3 * c + 2,
        1,
        c,
        c + 1,
        7,
        0,
        3 * c + 2,
        3 * c + 2,
        c - 1,
        0,
        0,
        4,
        2 * c + 3,
    ];
    let mut reused = vector_vm_harness::FVMInstance::new(opt)?;
    if !reused.is_valid() {
        return Err("reused vector_vm_harness::FVMInstance has no state".to_string());
    }
    for &count in &sequence {
        let expected = vector_vm_reference::FReferenceInterpreter::run(base_case, count)?;
        let actual = reused.execute(base_case, count)?;
        vector_vm_harness::compare_outputs(
            base_case,
            &expected,
            &actual,
            vector_vm_harness::G_FEW_ULPS_TOLERANCE,
            "reused state vs reference",
            true,
            None,
        )?;
        if count > 0 {
            check_chunk_count(count, c, reused.get_last_max_instances_per_chunk())?;
            let mut fresh = vector_vm_harness::FVMInstance::new(opt)?;
            let fresh_out = fresh.execute(base_case, count)?;
            if fresh.get_last_max_instances_per_chunk() != reused.get_last_max_instances_per_chunk()
            {
                return Err("reused state chunk decision differs from fresh".to_string());
            }
            vector_vm_harness::compare_outputs(
                base_case,
                &fresh_out,
                &actual,
                vector_vm_harness::G_EXACT_TOLERANCE,
                "reused state vs fresh state",
                true,
                None,
            )?;
        } else if actual.num_output_instances[0] != 0 {
            return Err("expected 0 output instances for NumInstances=0".to_string());
        }
    }
    let mut zero_inst = vector_vm_harness::FVMInstance::new(opt)?;
    for count in [0, 37, 0, 5] {
        let expected = vector_vm_reference::FReferenceInterpreter::run(base_case, count)?;
        let actual = zero_inst.execute(base_case, count)?;
        vector_vm_harness::compare_outputs(
            base_case,
            &expected,
            &actual,
            vector_vm_harness::G_FEW_ULPS_TOLERANCE,
            "zero instances reuse",
            true,
            None,
        )?;
    }
    let mut kill_case = base_case.clone();
    let counts = vector_vm_harness::get_chunk_boundary_instance_counts(c);
    run_chunk_keep_patterns(
        &mut kill_case,
        opt,
        &ALL_CHUNK_KEEP_PATTERNS,
        &counts,
        c,
        false,
    )
}

/// Run exec_index sweeps and dual-dataset chunking tests.
fn run_chunking_exec_index_and_datasets(checked: &mut BTreeSet<String>) -> Result<(), String> {
    let exec_case = make_many_temps_case(
        "many_temps_exec_index",
        ChunkFlags::EXEC_INDEX,
        G_PROBE_INSTANCES,
    );
    let exec_opt = vector_vm_harness::optimize_program(&exec_case.program);
    vector_vm_harness::maybe_check_golden("Chunking/many_temps_exec_index", &exec_opt, checked)?;
    let cap_exec = find_chunk_capacity(&exec_case, &exec_opt, |c| 4 * c + 6)?;
    let mut sweep = BTreeSet::new();
    for count in 1..=40 {
        sweep.insert(count);
    }
    for mult in 1..=4 {
        for delta in -6isize..=6 {
            let val = mult * cap_exec as isize + delta;
            if val > 0 {
                sweep.insert(val as usize);
            }
        }
    }
    for count in sweep {
        vector_vm_harness::run_and_compare(
            &exec_case,
            &exec_opt,
            count,
            vector_vm_harness::G_FEW_ULPS_TOLERANCE,
            true,
            None,
        )?;
    }

    let ds2_case = make_many_temps_case(
        "many_temps_two_datasets",
        ChunkFlags::KILL_FROM_INPUT.or(ChunkFlags::SECOND_DATA_SET),
        G_PROBE_INSTANCES,
    );
    let ds2_opt = vector_vm_harness::optimize_program(&ds2_case.program);
    vector_vm_harness::maybe_check_golden("Chunking/many_temps_two_datasets", &ds2_opt, checked)?;
    let cap_ds2 = find_chunk_capacity(&ds2_case, &ds2_opt, |c| 3 * c + 2)?;
    for count in vector_vm_harness::get_chunk_boundary_instance_counts(cap_ds2) {
        run_at_boundary(&ds2_case, &ds2_opt, count, cap_ds2, true)?;
    }
    Ok(())
}

/// Run persistent update_id and acquire_id chunking tests.
fn run_chunking_id_tests(checked: &mut BTreeSet<String>) -> Result<(), String> {
    let mut update_case = make_many_temps_case(
        "many_temps_update_id",
        ChunkFlags::KILL_FROM_INPUT.or(ChunkFlags::UPDATE_ID),
        G_PROBE_INSTANCES,
    );
    let update_opt = vector_vm_harness::optimize_program(&update_case.program);
    if !update_opt.contains_op(EVectorVMOp::update_id) {
        return Err("many_temps_update_id missing update_id".to_string());
    }
    vector_vm_harness::maybe_check_golden("Chunking/many_temps_update_id", &update_opt, checked)?;
    let cap_upd = find_chunk_capacity(&update_case, &update_opt, |c| 4 * c + 1)?;
    let mut id_counts = vector_vm_harness::get_chunk_boundary_instance_counts(cap_upd);
    id_counts.push(2 * cap_upd + 3);
    id_counts.push(4 * cap_upd + 1);
    run_chunk_keep_patterns(
        &mut update_case,
        &update_opt,
        &ALL_CHUNK_KEEP_PATTERNS,
        &id_counts,
        cap_upd,
        true,
    )?;

    let mut acq_case = make_many_temps_case(
        "many_temps_acquire_id",
        ChunkFlags::KILL_FROM_INPUT.or(ChunkFlags::ACQUIRE_ID),
        G_PROBE_INSTANCES,
    );
    let acq_opt = vector_vm_harness::optimize_program(&acq_case.program);
    if !acq_opt.contains_op(EVectorVMOp::acquire_id) {
        return Err("many_temps_acquire_id missing acquire_id".to_string());
    }
    vector_vm_harness::maybe_check_golden("Chunking/many_temps_acquire_id", &acq_opt, checked)?;
    let cap_acq = find_chunk_capacity(&acq_case, &acq_opt, |c| 4 * c + 1)?;
    let mut acq_counts = vector_vm_harness::get_chunk_boundary_instance_counts(cap_acq);
    acq_counts.push(2 * cap_acq + 3);
    acq_counts.push(4 * cap_acq + 1);
    let acq_patterns = [EChunkKeepPattern::Alternating, EChunkKeepPattern::KeepAll];
    run_chunk_keep_patterns(
        &mut acq_case,
        &acq_opt,
        &acq_patterns,
        &acq_counts,
        cap_acq,
        false,
    )
}

/// Optimize and verify reference execution for a no-live-temps test case.
fn nlt_optimize_and_run(
    case: &vector_vm_reference::FTestCase,
) -> Result<vector_vm_harness::FOptimizedProgram, String> {
    let opt = vector_vm_harness::optimize_program(&case.program);
    if opt.error_flags != 0 || opt.context_data.is_empty() {
        return Err(format!(
            "{} optimizer failure 0x{:08x}",
            case.program.name, opt.error_flags
        ));
    }
    for count in G_NO_LIVE_TEMPS_COUNTS {
        vector_vm_harness::run_and_compare(
            case,
            &opt,
            count,
            vector_vm_harness::G_EXACT_TOLERANCE,
            true,
            None,
        )?;
    }
    Ok(opt)
}

/// Run programs with minimal or empty live-temp footprints after optimization.
pub fn run_no_live_temps_tests() -> Result<(), String> {
    for (name, keep_bits) in [
        ("acquireindex_only_keep_all", G_KEEP_ALL_BITS),
        ("acquireindex_only_kill_all", G_KILL_ALL_BITS),
    ] {
        let mut asm = FAssembler::new();
        asm.enter_stat_scope(0)
            .acquire_index(0, constant(0), 0)
            .exit_stat_scope()
            .done();
        let case = vector_vm_reference::FTestCase {
            program: vector_vm_reference::FTestProgram {
                name: name.to_string(),
                bytecode: asm.get_bytecode().to_vec(),
                constants: vec![keep_bits],
                external_functions: Vec::new(),
            },
            inputs: vec![vector_vm_reference::FDataSetBuffers::default()],
            outputs: vec![vector_vm_reference::FOutputLayout::default()],
            ids: Vec::new(),
        };
        nlt_optimize_and_run(&case)?;
    }

    // AcquireIndex from input with no outputs.
    {
        let mut asm = FAssembler::new();
        asm.input(EVectorVMOp::inputdata_int32, 0, 0, 0)
            .acquire_index(0, reg(0), 1)
            .done();
        let case = vector_vm_reference::FTestCase {
            program: vector_vm_reference::FTestProgram {
                name: "acquireindex_from_input_no_outputs".to_string(),
                bytecode: asm.get_bytecode().to_vec(),
                constants: Vec::new(),
                external_functions: Vec::new(),
            },
            inputs: vec![vector_vm_reference::FDataSetBuffers {
                ints: vec![make_column(EValueKind::Bool, 0, G_NO_LIVE_TEMPS_MAX as i32)],
                ..vector_vm_reference::FDataSetBuffers::default()
            }],
            outputs: vec![vector_vm_reference::FOutputLayout::default()],
            ids: Vec::new(),
        };
        nlt_optimize_and_run(&case)?;
    }

    // Unused external function results & overwritten result & unused acquire_id / update_id without outputs.
    run_nlt_side_effect_cases()?;

    // Dead code elimination leaving only done ops.
    let mut asm_stat = FAssembler::new();
    asm_stat.enter_stat_scope(0).exit_stat_scope().done();
    let stat_opt = vector_vm_harness::optimize_program(&vector_vm_reference::FTestProgram {
        name: "stat_scopes_only".to_string(),
        bytecode: asm_stat.get_bytecode().to_vec(),
        constants: Vec::new(),
        external_functions: Vec::new(),
    });
    if stat_opt.error_flags != 0
        || op_from_u8(stat_opt.optimized_bytecode[0]) != Some(EVectorVMOp::done)
    {
        return Err("stat_scopes_only expected done-only bytecode".to_string());
    }
    Ok(())
}

/// Verify side-effecting calls remain active even when results are unread.
fn run_nlt_side_effect_cases() -> Result<(), String> {
    let counter = Arc::new(AtomicI32::new(0));
    let mut asm = FAssembler::new();
    asm.input(EVectorVMOp::inputdata_int32, 0, 0, 0)
        .exec_index(1)
        .external_function_call(0, &[reg(0)], &[2])
        .acquire_index(0, constant(0), 3)
        .done();
    let case = vector_vm_reference::FTestCase {
        program: vector_vm_reference::FTestProgram {
            name: "unused_exec_index_and_ext".to_string(),
            bytecode: asm.get_bytecode().to_vec(),
            constants: vec![G_KEEP_ALL_BITS],
            external_functions: vec![vector_vm_reference::FTestExternalFunction {
                num_inputs: 1,
                num_outputs: 1,
                function: Arc::new(|i, o| o[0] = i[0].wrapping_mul(3)),
                writes_outputs_before_reading_inputs: false,
                vm_instance_count: Some(counter.clone()),
            }],
        },
        inputs: vec![vector_vm_reference::FDataSetBuffers {
            ints: vec![make_column(EValueKind::Int, 0, G_NO_LIVE_TEMPS_MAX as i32)],
            ..vector_vm_reference::FDataSetBuffers::default()
        }],
        outputs: vec![vector_vm_reference::FOutputLayout::default()],
        ids: Vec::new(),
    };
    let opt = nlt_optimize_and_run(&case)?;
    let expected_calls: i32 = G_NO_LIVE_TEMPS_COUNTS.iter().map(|&n| n as i32).sum();
    if !opt.contains_op(EVectorVMOp::external_func_call)
        || counter.load(Ordering::Relaxed) != expected_calls
    {
        return Err("unused external function call was dropped or wrong call count".to_string());
    }

    for used_result in [0u16, 1u16] {
        let mut asm_acq = FAssembler::new();
        asm_acq.acquire_index(0, constant(0), 0).acquire_id(0, 1, 2);
        asm_acq
            .output(EVectorVMOp::outputdata_int32, 0, 0, reg(1 + used_result), 0)
            .done();
        let acq_case = vector_vm_reference::FTestCase {
            program: vector_vm_reference::FTestProgram {
                name: format!("acquire_id_result_{used_result}"),
                bytecode: asm_acq.get_bytecode().to_vec(),
                constants: vec![G_KEEP_ALL_BITS],
                external_functions: Vec::new(),
            },
            inputs: vec![vector_vm_reference::FDataSetBuffers::default()],
            outputs: vec![vector_vm_reference::FOutputLayout {
                num_ints: 1,
                ..vector_vm_reference::FOutputLayout::default()
            }],
            ids: vec![vector_vm_harness::make_id_tables(
                G_NO_LIVE_TEMPS_MAX,
                2 * G_NO_LIVE_TEMPS_MAX + 64,
                -1,
                vector_vm_harness::G_ID_SPACE,
            )],
        };
        nlt_optimize_and_run(&acq_case)?;
    }

    let mut asm_upd = FAssembler::new();
    let id_col: Vec<u32> = (0..G_NO_LIVE_TEMPS_MAX)
        .map(|i| vector_vm_harness::make_unique_id(i, vector_vm_harness::G_ID_SPACE) as u32)
        .collect();
    asm_upd
        .input(EVectorVMOp::inputdata_int32, 0, 0, 0)
        .input(EVectorVMOp::inputdata_int32, 0, 1, 1)
        .input(EVectorVMOp::inputdata_int32, 0, 2, 2)
        .acquire_index(0, reg(0), 3)
        .update_id(0, 1, 2)
        .done();
    let upd_case = vector_vm_reference::FTestCase {
        program: vector_vm_reference::FTestProgram {
            name: "update_id_without_outputs".to_string(),
            bytecode: asm_upd.get_bytecode().to_vec(),
            constants: Vec::new(),
            external_functions: Vec::new(),
        },
        inputs: vec![vector_vm_reference::FDataSetBuffers {
            ints: vec![
                make_column(EValueKind::Bool, 0, G_NO_LIVE_TEMPS_MAX as i32),
                id_col,
                make_column(EValueKind::Int, 2, G_NO_LIVE_TEMPS_MAX as i32),
            ],
            ..vector_vm_reference::FDataSetBuffers::default()
        }],
        outputs: vec![vector_vm_reference::FOutputLayout::default()],
        ids: vec![vector_vm_harness::make_id_tables(
            5,
            G_NO_LIVE_TEMPS_MAX + 64,
            7,
            vector_vm_harness::G_ID_SPACE,
        )],
    };
    nlt_optimize_and_run(&upd_case)?;
    Ok(())
}

/// Align byte offset up to a 16-byte boundary.
fn align16(value: usize) -> usize {
    (value + 15) & !15
}

struct VerifierTableOffsets {
    bytecode_offset: usize,
    const_remap_offset: usize,
    output_remap_data_type_offset: usize,
    output_remap_dst_offset: usize,
    ext_fn_offset: usize,
}

/// Compute frozen table byte offsets matching `VectorVMBridge`.
fn compute_offsets(context_data: &[u8]) -> Result<VerifierTableOffsets, String> {
    let mut ctx = types::FVectorVMRuntimeContext::default();
    bridge::thaw_runtime_context(context_data, &mut ctx)?;
    let bytecode_offset = align16(56);
    let const_remap_offset = align16(bytecode_offset + ctx.num_bytecode_bytes as usize);
    let input_remap_offset = align16(const_remap_offset + usize::from(ctx.num_consts_remapped) * 2);
    let input_ds_offsets = align16(input_remap_offset + usize::from(ctx.num_inputs_remapped) * 2);
    let out_ds_idx = align16(input_ds_offsets + usize::from(ctx.num_input_data_sets) * 16);
    let output_remap_data_type_offset = align16(out_ds_idx + usize::from(ctx.num_outputs_remapped));
    let output_remap_dst_offset =
        align16(output_remap_data_type_offset + usize::from(ctx.num_outputs_remapped) * 2);
    let ext_fn_offset =
        align16(output_remap_dst_offset + usize::from(ctx.num_outputs_remapped) * 2);
    Ok(VerifierTableOffsets {
        bytecode_offset,
        const_remap_offset,
        output_remap_data_type_offset,
        output_remap_dst_offset,
        ext_fn_offset,
    })
}

/// Build a baseline program exercising every category decoded by the verifier.
fn make_verifier_program() -> vector_vm_reference::FTestProgram {
    let mut asm = FAssembler::new();
    asm.input(EVectorVMOp::inputdata_float, 0, 0, 0)
        .input(EVectorVMOp::inputdata_int32, 0, 0, 1)
        .op(EVectorVMOp::mul, &[reg(0), constant(1)], 2)
        .external_function_call(0, &[reg(1), reg(1)], &[3])
        .acquire_index(0, constant(0), 4)
        .output(EVectorVMOp::outputdata_float, 0, 4, reg(2), 0)
        .output(EVectorVMOp::outputdata_int32, 0, 4, reg(3), 0)
        .done();
    vector_vm_reference::FTestProgram {
        name: "verifier".to_string(),
        bytecode: asm.get_bytecode().to_vec(),
        constants: vec![G_KEEP_ALL_BITS, vector_vm_reference::as_bits(2.0)],
        external_functions: vec![vector_vm_reference::FTestExternalFunction {
            num_inputs: 2,
            num_outputs: 1,
            function: Arc::new(|i, o| o[0] = i[0].wrapping_add(i[1])),
            writes_outputs_before_reading_inputs: false,
            vm_instance_count: None,
        }],
    }
}

/// Locate the byte offset of `target` inside optimizer output bytecode.
fn find_verifier_op(bytecode: &[u8], target: EVectorVMOp) -> Option<usize> {
    let mut pos = 0usize;
    while pos < bytecode.len() {
        let op = op_from_u8(bytecode[pos])?;
        if op == target {
            return Some(pos);
        }
        pos += match op {
            EVectorVMOp::acquireindex => 4,
            EVectorVMOp::mul => 7,
            EVectorVMOp::update_id => 6,
            EVectorVMOp::external_func_call => 3 + 2 * 3,
            EVectorVMOp::outputdata_float
            | EVectorVMOp::outputdata_int32
            | EVectorVMOp::outputdata_half
            | EVectorVMOp::outputdata_float_from_half
            | EVectorVMOp::outputdata_half_from_half => 3 + 4 * bytecode[pos + 1] as usize,
            _ => return None,
        };
    }
    None
}

/// Assert that `verify_context_data` rejects mutated data with the expected error text.
fn rejects_with(what: &str, data: &[u8], expected_substr: &str) -> Result<(), String> {
    match bridge::verify_context_data(data) {
        Ok(()) => Err(format!("verifier accepted context data with {what}")),
        Err(err) => {
            if !expected_substr.is_empty() && !err.contains(expected_substr) {
                return Err(format!(
                    "verifier rejected {what} for another reason: {err}"
                ));
            }
            Ok(())
        }
    }
}

/// Run verifier corruption, constant-operand rejection, and freeze parity tests.
pub fn run_verifier_tests() -> Result<(), String> {
    let program = make_verifier_program();
    let optimized = vector_vm_harness::optimize_program(&program);
    if optimized.error_flags != 0 {
        return Err("verifier test program optimization failed".to_string());
    }
    bridge::verify_context_data(&optimized.context_data)?;
    let valid = &optimized.context_data;
    let offsets = compute_offsets(valid)?;

    rejects_with("empty data", &[], "")?;
    rejects_with("truncated header", &valid[..16], "")?;
    rejects_with("truncated tables", &valid[..valid.len() - 16], "")?;

    let mut cut = valid.clone();
    cut[0..4].copy_from_slice(&1u32.to_le_bytes());
    rejects_with("bytecode cut short", &cut, "")?;

    let mut bad_op = valid.clone();
    bad_op[offsets.bytecode_offset] = 0xFE;
    rejects_with("unknown opcode", &bad_op, "")?;

    let mul_pos = find_verifier_op(&optimized.optimized_bytecode, EVectorVMOp::mul)
        .ok_or("mul not found in verifier bytecode")?;
    let mut bad_reg = valid.clone();
    bad_reg[offsets.bytecode_offset + mul_pos + 1..offsets.bytecode_offset + mul_pos + 3]
        .copy_from_slice(&0x7FFFu16.to_le_bytes());
    rejects_with("out-of-range register operand", &bad_reg, "")?;

    let const_reg = optimized.num_temp_registers as u16;
    let mut write_const = valid.clone();
    write_const[offsets.bytecode_offset + mul_pos + 5..offsets.bytecode_offset + mul_pos + 7]
        .copy_from_slice(&const_reg.to_le_bytes());
    rejects_with("writing constant register", &write_const, "")?;

    let mut big_ext = valid.clone();
    big_ext[offsets.ext_fn_offset + 8..offsets.ext_fn_offset + 12]
        .copy_from_slice(&40i32.to_le_bytes());
    rejects_with(
        "extfn exceeds decode buffer",
        &big_ext,
        "the decode buffer holds",
    )?;

    let mut bad_out_type = valid.clone();
    bad_out_type[offsets.output_remap_data_type_offset] = 7;
    rejects_with("unknown output type", &bad_out_type, "")?;

    let mut bad_dst = valid.clone();
    for out_idx in 0..optimized.num_output_instructions as usize {
        bad_dst[offsets.output_remap_dst_offset + 2 * out_idx] = 0xFF;
        bad_dst[offsets.output_remap_dst_offset + 2 * out_idx + 1] = 0xFF;
    }
    rejects_with("outputs with no dst", &bad_dst, "output register")?;

    let mut bad_const_remap = valid.clone();
    bad_const_remap[offsets.const_remap_offset] = 0xFF;
    bad_const_remap[offsets.const_remap_offset + 1] = 0xFF;
    rejects_with(
        "const remapped out of bounds",
        &bad_const_remap,
        "are allocated",
    )?;

    let mut bad_temps = valid.clone();
    bad_temps[10..14].copy_from_slice(&(1u32 << 17).to_le_bytes());
    rejects_with("too many temp registers", &bad_temps, "temp registers")?;

    let mut bad_dummy = valid.clone();
    bad_dummy[34..38].copy_from_slice(&0xFFFFu32.to_le_bytes());
    rejects_with("too many dummy registers", &bad_dummy, "dummy registers")?;

    run_verifier_freeze_parity(&program, &optimized)
}

/// Verify `freeze_optimized_program` matches `freeze_optimizer_context` byte for byte.
fn run_verifier_freeze_parity(
    program: &vector_vm_reference::FTestProgram,
    optimized: &vector_vm_harness::FOptimizedProgram,
) -> Result<(), String> {
    let mut ctx = types::FVectorVMRuntimeContext::default();
    bridge::thaw_runtime_context(&optimized.context_data, &mut ctx)?;
    let opt_prog = optimized_program::FVectorVMOptimizedProgram {
        bytecode: ctx.output_bytecode,
        const_remap: ctx.const_remap,
        input_remap_table: ctx.input_remap_table,
        input_data_set_offsets: ctx.input_data_set_offsets,
        output_remap_data_set_idx: ctx.output_remap_data_set_idx,
        output_remap_data_type: ctx.output_remap_data_type,
        output_remap_dst: ctx.output_remap_dst,
        ext_fn_num_inputs: program
            .external_functions
            .iter()
            .map(|f| f.num_inputs)
            .collect(),
        ext_fn_num_outputs: program
            .external_functions
            .iter()
            .map(|f| f.num_outputs)
            .collect(),
        max_output_data_set: ctx.max_output_data_set,
        num_consts_alloced: ctx.num_consts_alloced,
        num_temp_registers: ctx.num_temp_registers,
        num_no_advance_inputs: ctx.num_no_advance_inputs,
        num_output_instructions: ctx.num_output_instructions,
        max_ext_fn_registers: ctx.max_ext_fn_registers,
        num_dummy_regs_req: ctx.num_dummy_regs_req,
        max_ext_fn_used: ctx.max_ext_fn_used,
        flags: ctx.flags,
    };
    let mut ext_table: Vec<types::FVectorVMExtFunctionData> = program
        .external_functions
        .iter()
        .map(|f| types::FVectorVMExtFunctionData {
            function: None,
            num_inputs: f.num_inputs,
            num_outputs: f.num_outputs,
        })
        .collect();
    let frozen = bridge::freeze_optimized_program(&opt_prog, &ext_table, ctx.optimize_hash_id)?;
    if frozen != optimized.context_data {
        return Err(
            "freeze_optimized_program output differs from freeze_optimizer_context".to_string(),
        );
    }
    ext_table[0].num_inputs += 1;
    if bridge::freeze_optimized_program(&opt_prog, &ext_table, ctx.optimize_hash_id).is_ok() {
        return Err("freeze_optimized_program accepted mismatched ext fn table".to_string());
    }
    Ok(())
}
