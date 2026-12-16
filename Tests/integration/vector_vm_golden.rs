use super::vector_vm_harness;
use super::vector_vm_reference;
use super::vector_vm_suites::{run_chunking_tests, run_no_live_temps_tests, run_verifier_tests};
use crate::vvm_assembler::{FAssembler, FOperand, constant, reg};
use crate::vvm_assembler::{get_op_name, get_op_num_inputs};
use crate::vvm_test_values::{EValueKind, is_int_kind, make_column, make_value};
use niagara::vector_vm::EVectorVMOp;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;

const G_OP_TEST_COUNTS: [usize; 7] = [1, 3, 4, 5, 7, 8, 37];
const G_MAX_OP_TEST_INSTANCES: usize = 64;
const G_CAPACITY_COLUMN_LENGTH: usize = 1 << 16;
const G_KEEP_ALL_CONST: u16 = 0;
const VVM_FLAG_HAS_RAND_INSTRUCTION: u32 = 1 << 3;
const GOLDEN_DIRECTORIES: [&str; 8] = [
    "Chunking",
    "Fused",
    "IDs",
    "Input",
    "Ops",
    "Optimizer",
    "Output",
    "Step13",
];

/// Build an approximate float comparison tolerance preset.
const fn approx(max_ulps: i64, max_abs_error: f32) -> vector_vm_harness::FFloatTolerance {
    vector_vm_harness::FFloatTolerance::ulps(max_ulps, max_abs_error)
}

#[derive(Clone, Copy)]
struct FAluSpec {
    op: EVectorVMOp,
    inputs: [EValueKind; 3],
    int_output: bool,
    tolerance: vector_vm_harness::FFloatTolerance,
}

const EV_F: EValueKind = EValueKind::Float;
const EV_P: EValueKind = EValueKind::Positive;
const EV_U: EValueKind = EValueKind::Unit;
const EV_NZ: EValueKind = EValueKind::NonZero;
const EV_E: EValueKind = EValueKind::Exponent;
const EV_A: EValueKind = EValueKind::Angle;
const EV_T: EValueKind = EValueKind::Tangent;
const EV_I: EValueKind = EValueKind::Int;
const EV_S: EValueKind = EValueKind::Shift;
const EV_B: EValueKind = EValueKind::Bool;

/// Construct an `FAluSpec` descriptor entry.
const fn alu(
    op: EVectorVMOp,
    i0: EValueKind,
    i1: EValueKind,
    i2: EValueKind,
    int_output: bool,
    tolerance: vector_vm_harness::FFloatTolerance,
) -> FAluSpec {
    FAluSpec {
        op,
        inputs: [i0, i1, i2],
        int_output,
        tolerance,
    }
}

const G_ALU_SPECS: [FAluSpec; 76] = [
    alu(
        EVectorVMOp::add,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::sub,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::mul,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::div,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::mad,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_FEW_ULPS_TOLERANCE,
    ),
    alu(
        EVectorVMOp::lerp,
        EV_F,
        EV_F,
        EV_U,
        false,
        vector_vm_harness::G_FEW_ULPS_TOLERANCE,
    ),
    alu(
        EVectorVMOp::rcp,
        EV_F,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::rsq,
        EV_F,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::sqrt,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::neg,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::abs,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::exp,
        EV_E,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::exp2,
        EV_E,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::log,
        EV_F,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::log2,
        EV_P,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::sin,
        EV_A,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::cos,
        EV_A,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::tan,
        EV_T,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::asin,
        EV_U,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::acos,
        EV_U,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::atan,
        EV_F,
        EV_F,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::atan2,
        EV_F,
        EV_NZ,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::ceil,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::floor,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::fmod,
        EV_F,
        EV_NZ,
        EV_F,
        false,
        vector_vm_harness::G_FEW_ULPS_TOLERANCE,
    ),
    alu(
        EVectorVMOp::frac,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::trunc,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::clamp,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::min,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::max,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::pow,
        EV_F,
        EV_E,
        EV_F,
        false,
        approx(32, 2.0e-6),
    ),
    alu(
        EVectorVMOp::round,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::sign,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::step,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::noise,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmplt,
        EV_F,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmple,
        EV_F,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmpgt,
        EV_F,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmpge,
        EV_F,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmpeq,
        EV_F,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmpneq,
        EV_F,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::select,
        EV_B,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::addi,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::subi,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::muli,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::divi,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::clampi,
        EV_I,
        EV_I,
        EV_I,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::mini,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::maxi,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::absi,
        EV_I,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::negi,
        EV_I,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::signi,
        EV_I,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmplti,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmplei,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmpgti,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmpgei,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmpeqi,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::cmpneqi,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::bit_and,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::bit_or,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::bit_xor,
        EV_I,
        EV_I,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::bit_not,
        EV_I,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::bit_lshift,
        EV_I,
        EV_S,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::bit_rshift,
        EV_I,
        EV_S,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::logic_and,
        EV_B,
        EV_B,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::logic_or,
        EV_B,
        EV_B,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::logic_xor,
        EV_B,
        EV_B,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::logic_not,
        EV_B,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::f2i,
        EV_F,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::i2f,
        EV_I,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::f2b,
        EV_F,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::b2f,
        EV_B,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::i2b,
        EV_I,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::b2i,
        EV_B,
        EV_F,
        EV_F,
        true,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::noise2D,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
    alu(
        EVectorVMOp::noise3D,
        EV_F,
        EV_F,
        EV_F,
        false,
        vector_vm_harness::G_EXACT_TOLERANCE,
    ),
];

#[derive(Clone, Copy)]
struct FFusionSpec {
    fused: EVectorVMOp,
    first: EVectorVMOp,
    first_inputs: [EValueKind; 3],
    second: EVectorVMOp,
    chain_slot: usize,
    second_inputs: [EValueKind; 3],
    int_output: bool,
}

/// Construct an `FFusionSpec` descriptor entry.
const fn fuse(
    fused: EVectorVMOp,
    first: EVectorVMOp,
    f_in: [EValueKind; 3],
    second: EVectorVMOp,
    chain_slot: usize,
    s_in: [EValueKind; 3],
    int_output: bool,
) -> FFusionSpec {
    FFusionSpec {
        fused,
        first,
        first_inputs: f_in,
        second,
        chain_slot,
        second_inputs: s_in,
        int_output,
    }
}

const G_FUSION_SPECS: [FFusionSpec; 72] = [
    fuse(
        EVectorVMOp::cmplt_select,
        EVectorVMOp::cmplt,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::select,
        0,
        [EV_B, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::cmple_select,
        EVectorVMOp::cmple,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::select,
        0,
        [EV_B, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::cmpeq_select,
        EVectorVMOp::cmpeq,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::select,
        0,
        [EV_B, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::cmplti_select,
        EVectorVMOp::cmplti,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::select,
        0,
        [EV_B, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::cmplei_select,
        EVectorVMOp::cmplei,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::select,
        0,
        [EV_B, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::cmpeqi_select,
        EVectorVMOp::cmpeqi,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::select,
        0,
        [EV_B, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::cmplt_logic_and,
        EVectorVMOp::cmplt,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmple_logic_and,
        EVectorVMOp::cmple,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpgt_logic_and,
        EVectorVMOp::cmpgt,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpge_logic_and,
        EVectorVMOp::cmpge,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpeq_logic_and,
        EVectorVMOp::cmpeq,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpne_logic_and,
        EVectorVMOp::cmpneq,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmplti_logic_and,
        EVectorVMOp::cmplti,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmplei_logic_and,
        EVectorVMOp::cmplei,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpgti_logic_and,
        EVectorVMOp::cmpgti,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpgei_logic_and,
        EVectorVMOp::cmpgei,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpeqi_logic_and,
        EVectorVMOp::cmpeqi,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpnei_logic_and,
        EVectorVMOp::cmpneqi,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_and,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmplt_logic_or,
        EVectorVMOp::cmplt,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmple_logic_or,
        EVectorVMOp::cmple,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpgt_logic_or,
        EVectorVMOp::cmpgt,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpge_logic_or,
        EVectorVMOp::cmpge,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpeq_logic_or,
        EVectorVMOp::cmpeq,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpne_logic_or,
        EVectorVMOp::cmpneq,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmplti_logic_or,
        EVectorVMOp::cmplti,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmplei_logic_or,
        EVectorVMOp::cmplei,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpgti_logic_or,
        EVectorVMOp::cmpgti,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpgei_logic_or,
        EVectorVMOp::cmpgei,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpeqi_logic_or,
        EVectorVMOp::cmpeqi,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::cmpnei_logic_or,
        EVectorVMOp::cmpneqi,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::logic_or,
        0,
        [EV_B, EV_B, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::mad_add,
        EVectorVMOp::mad,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::add,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mad_sub0,
        EVectorVMOp::mad,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::sub,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mad_sub1,
        EVectorVMOp::mad,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::sub,
        1,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mad_mul,
        EVectorVMOp::mad,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::mul,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mad_sqrt,
        EVectorVMOp::mad,
        [EV_P, EV_P, EV_P],
        EVectorVMOp::sqrt,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mad_mad0,
        EVectorVMOp::mad,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::mad,
        2,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mad_mad1,
        EVectorVMOp::mad,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::mad,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mul_mad0,
        EVectorVMOp::mul,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::mad,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mul_mad1,
        EVectorVMOp::mul,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::mad,
        2,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mul_add,
        EVectorVMOp::mul,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::add,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mul_sub0,
        EVectorVMOp::mul,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::sub,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mul_sub1,
        EVectorVMOp::mul,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::sub,
        1,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mul_mul,
        EVectorVMOp::mul,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::mul,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::mul_max,
        EVectorVMOp::mul,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::max,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::add_mad1,
        EVectorVMOp::add,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::mad,
        2,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::add_add,
        EVectorVMOp::add,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::add,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::sub_cmplt1,
        EVectorVMOp::sub,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::cmplt,
        1,
        [EV_F, EV_F, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::sub_neg,
        EVectorVMOp::sub,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::neg,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::sub_mul,
        EVectorVMOp::sub,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::mul,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::div_mad0,
        EVectorVMOp::div,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::mad,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::div_f2i,
        EVectorVMOp::div,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::f2i,
        0,
        [EV_F, EV_F, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::div_mul,
        EVectorVMOp::div,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::mul,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::muli_addi,
        EVectorVMOp::muli,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::addi,
        0,
        [EV_I, EV_I, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::addi_bit_rshift,
        EVectorVMOp::addi,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::bit_rshift,
        0,
        [EV_I, EV_S, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::addi_muli,
        EVectorVMOp::addi,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::muli,
        0,
        [EV_I, EV_I, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::i2f_div0,
        EVectorVMOp::i2f,
        [EV_I, EV_F, EV_F],
        EVectorVMOp::div,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::i2f_div1,
        EVectorVMOp::i2f,
        [EV_I, EV_F, EV_F],
        EVectorVMOp::div,
        1,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::i2f_mul,
        EVectorVMOp::i2f,
        [EV_I, EV_F, EV_F],
        EVectorVMOp::mul,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::i2f_mad0,
        EVectorVMOp::i2f,
        [EV_I, EV_F, EV_F],
        EVectorVMOp::mad,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::i2f_mad1,
        EVectorVMOp::i2f,
        [EV_I, EV_F, EV_F],
        EVectorVMOp::mad,
        2,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::f2i_select1,
        EVectorVMOp::f2i,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::select,
        1,
        [EV_B, EV_I, EV_I],
        true,
    ),
    fuse(
        EVectorVMOp::f2i_maxi,
        EVectorVMOp::f2i,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::maxi,
        0,
        [EV_I, EV_I, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::f2i_addi,
        EVectorVMOp::f2i,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::addi,
        0,
        [EV_I, EV_I, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::fmod_add,
        EVectorVMOp::fmod,
        [EV_F, EV_NZ, EV_F],
        EVectorVMOp::add,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::bit_and_i2f,
        EVectorVMOp::bit_and,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::i2f,
        0,
        [EV_I, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::bit_rshift_bit_and,
        EVectorVMOp::bit_rshift,
        [EV_I, EV_S, EV_F],
        EVectorVMOp::bit_and,
        0,
        [EV_I, EV_I, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::neg_cmplt,
        EVectorVMOp::neg,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::cmplt,
        0,
        [EV_F, EV_F, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::bit_or_muli,
        EVectorVMOp::bit_or,
        [EV_I, EV_I, EV_F],
        EVectorVMOp::muli,
        0,
        [EV_I, EV_I, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::bit_lshift_bit_or,
        EVectorVMOp::bit_lshift,
        [EV_I, EV_S, EV_F],
        EVectorVMOp::bit_or,
        0,
        [EV_I, EV_I, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::max_f2i,
        EVectorVMOp::max,
        [EV_F, EV_F, EV_F],
        EVectorVMOp::f2i,
        0,
        [EV_F, EV_F, EV_F],
        true,
    ),
    fuse(
        EVectorVMOp::select_mul,
        EVectorVMOp::select,
        [EV_B, EV_F, EV_F],
        EVectorVMOp::mul,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
    fuse(
        EVectorVMOp::select_add,
        EVectorVMOp::select,
        [EV_B, EV_F, EV_F],
        EVectorVMOp::add,
        0,
        [EV_F, EV_F, EV_F],
        false,
    ),
];

struct FProgramBuilder {
    case: vector_vm_reference::FTestCase,
    asm: FAssembler,
    column_length: usize,
}

impl FProgramBuilder {
    /// Construct a single-dataset test program builder with initial keep-all constant.
    fn new(name: &str, column_length: usize) -> Self {
        Self {
            case: vector_vm_reference::FTestCase {
                program: vector_vm_reference::FTestProgram {
                    name: name.to_string(),
                    bytecode: Vec::new(),
                    constants: vec![0xFFFF_FFFF],
                    external_functions: Vec::new(),
                },
                inputs: vec![vector_vm_reference::FDataSetBuffers::default()],
                outputs: vec![vector_vm_reference::FOutputLayout::default()],
                ids: Vec::new(),
            },
            asm: FAssembler::new(),
            column_length,
        }
    }

    /// Push a constant value and return its operand handle.
    fn add_constant(&mut self, value: u32) -> FOperand {
        self.case.program.constants.push(value);
        constant((self.case.program.constants.len() - 1) as u16)
    }

    /// Append a typed input column and emit its inputdata instruction.
    fn add_input(&mut self, kind: EValueKind, operand: i32, dst_reg: u16) -> FOperand {
        let ds = &mut self.case.inputs[0];
        let col = make_column(kind, operand, self.column_length as i32);
        if is_int_kind(kind) {
            self.asm.input(
                EVectorVMOp::inputdata_int32,
                0,
                ds.ints.len() as u16,
                dst_reg,
            );
            ds.ints.push(col);
        } else {
            self.asm.input(
                EVectorVMOp::inputdata_float,
                0,
                ds.floats.len() as u16,
                dst_reg,
            );
            ds.floats.push(col);
        }
        reg(dst_reg)
    }

    /// Append an output column and emit its outputdata instruction.
    fn output_all(&mut self, index_reg: u16, src: FOperand, int_out: bool) {
        let layout = &mut self.case.outputs[0];
        if int_out {
            self.asm.output(
                EVectorVMOp::outputdata_int32,
                0,
                index_reg,
                src,
                layout.num_ints as u16,
            );
            layout.num_ints += 1;
        } else {
            self.asm.output(
                EVectorVMOp::outputdata_float,
                0,
                index_reg,
                src,
                layout.num_floats as u16,
            );
            layout.num_floats += 1;
        }
    }

    /// Terminate bytecode with `done` and return the assembled `vector_vm_reference::FTestCase`.
    fn finish(mut self) -> vector_vm_reference::FTestCase {
        self.asm.done();
        self.case.program.bytecode = self.asm.get_bytecode().to_vec();
        self.case
    }
}

/// Build `"R"`/`"C"` operand pattern suffix string for snapshot naming.
fn operand_pattern(num_inputs: usize, const_mask: u32) -> String {
    (0..num_inputs)
        .map(|i| {
            if (const_mask & (1 << i)) != 0 {
                'C'
            } else {
                'R'
            }
        })
        .collect()
}

/// Optimize `case`, validate zero error flags, and run against reference at `counts`.
fn optimize_and_compare(
    case: &vector_vm_reference::FTestCase,
    tolerance: vector_vm_harness::FFloatTolerance,
    counts: &[usize],
    mut out_stats: Option<&mut vector_vm_harness::FFloatErrorStats>,
) -> Result<vector_vm_harness::FOptimizedProgram, String> {
    let opt = vector_vm_harness::optimize_program(&case.program);
    if opt.error_flags != 0 || opt.context_data.is_empty() {
        return Err(format!(
            "{} optimizer failed (0x{:08x})",
            case.program.name, opt.error_flags
        ));
    }
    for &count in counts {
        vector_vm_harness::run_and_compare(
            case,
            &opt,
            count,
            tolerance,
            true,
            out_stats.as_deref_mut(),
        )?;
    }
    Ok(opt)
}

/// Build an ALU test case with operand constant-mask bits.
fn make_alu_case(
    spec: FAluSpec,
    const_mask: u32,
    column_length: usize,
) -> vector_vm_reference::FTestCase {
    let num_inputs = get_op_num_inputs(spec.op) as usize;
    let name = format!(
        "{}_{}",
        get_op_name(spec.op),
        operand_pattern(num_inputs, const_mask)
    );
    let mut b = FProgramBuilder::new(&name, column_length);
    let mut operands = Vec::with_capacity(num_inputs);
    for (idx, &kind) in spec.inputs.iter().enumerate().take(num_inputs) {
        if (const_mask & (1 << idx)) != 0 {
            operands.push(b.add_constant(make_value(kind, idx as i32, 1)));
        } else {
            operands.push(b.add_input(kind, idx as i32, idx as u16));
        }
    }
    b.asm.op(spec.op, &operands, 10);
    b.asm.acquire_index(0, constant(G_KEEP_ALL_CONST), 11);
    b.output_all(11, reg(10), spec.int_output);
    b.finish()
}

/// Execute ALU snapshot verification and runtime reference parity for all 76 ops.
fn run_alu_tests(checked: &mut BTreeSet<String>) -> Result<(), String> {
    for spec in G_ALU_SPECS {
        let num_inputs = get_op_num_inputs(spec.op) as usize;
        let mut golden = String::new();
        let mut stats = vector_vm_harness::FFloatErrorStats::default();
        for mask in 0..(1u32 << num_inputs) {
            let case = make_alu_case(spec, mask, G_MAX_OP_TEST_INSTANCES);
            let opt =
                optimize_and_compare(&case, spec.tolerance, &G_OP_TEST_COUNTS, Some(&mut stats))?;
            golden.push_str(&opt.make_snapshot(&case.program.name));
        }
        vector_vm_harness::maybe_check_golden_text(
            &format!("Ops/{}", get_op_name(spec.op)),
            &golden,
            checked,
        )?;
    }

    // Extra standalone Ops snapshots: exec_index, fasi_iasf, stat_scopes, random, randomi.
    run_extra_ops_tests(checked)
}

/// Verify exec_index, fasi/iasf, stat_scopes, random, randomi, and external_func_call ops.
fn run_extra_ops_tests(checked: &mut BTreeSet<String>) -> Result<(), String> {
    let counts5 = [1, 3, 4, 5, 37];
    let mut b_exec = FProgramBuilder::new("exec_index", G_MAX_OP_TEST_INSTANCES);
    b_exec
        .asm
        .exec_index(0)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 1);
    b_exec.output_all(1, reg(0), true);
    let exec_opt = optimize_and_compare(
        &b_exec.finish(),
        vector_vm_harness::G_EXACT_TOLERANCE,
        &counts5,
        None,
    )?;
    vector_vm_harness::maybe_check_golden("Ops/exec_index", &exec_opt, checked)?;

    let mut fasi_golden = String::new();
    let mut b_iasf = FProgramBuilder::new("iasf", G_MAX_OP_TEST_INSTANCES);
    b_iasf.add_input(EV_I, 0, 0);
    b_iasf.add_input(EV_I, 1, 1);
    let zero_f = b_iasf.add_constant(vector_vm_reference::as_bits(0.0));
    b_iasf
        .asm
        .op(EVectorVMOp::iasf, &[reg(0)], 2)
        .op(EVectorVMOp::add, &[reg(2), zero_f], 3);
    b_iasf.asm.acquire_index(0, constant(G_KEEP_ALL_CONST), 4);
    b_iasf.output_all(4, reg(2), false);
    b_iasf.output_all(4, reg(1), true);
    fasi_golden.push_str(
        &optimize_and_compare(
            &b_iasf.finish(),
            vector_vm_harness::G_EXACT_TOLERANCE,
            &G_OP_TEST_COUNTS,
            None,
        )?
        .make_snapshot("iasf"),
    );

    let mut b_fasi = FProgramBuilder::new("fasi", G_MAX_OP_TEST_INSTANCES);
    b_fasi.add_input(EV_F, 0, 0);
    let one_i = b_fasi.add_constant(1);
    b_fasi
        .asm
        .op(EVectorVMOp::fasi, &[reg(0)], 1)
        .op(EVectorVMOp::addi, &[reg(1), one_i], 2);
    b_fasi.asm.acquire_index(0, constant(G_KEEP_ALL_CONST), 3);
    b_fasi.output_all(3, reg(2), true);
    fasi_golden.push_str(
        &optimize_and_compare(
            &b_fasi.finish(),
            vector_vm_harness::G_EXACT_TOLERANCE,
            &G_OP_TEST_COUNTS,
            None,
        )?
        .make_snapshot("fasi"),
    );
    vector_vm_harness::maybe_check_golden_text("Ops/fasi_iasf", &fasi_golden, checked)?;

    let mut b_stat = FProgramBuilder::new("stat_scopes", G_MAX_OP_TEST_INSTANCES);
    b_stat.add_input(EV_F, 0, 0);
    b_stat.add_input(EV_F, 1, 1);
    b_stat
        .asm
        .enter_stat_scope(3)
        .op(EVectorVMOp::add, &[reg(0), reg(1)], 2)
        .enter_stat_scope(4)
        .op(EVectorVMOp::mul, &[reg(2), reg(1)], 3)
        .exit_stat_scope()
        .exit_stat_scope()
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 4);
    b_stat.output_all(4, reg(3), false);
    let stat_opt = optimize_and_compare(
        &b_stat.finish(),
        vector_vm_harness::G_EXACT_TOLERANCE,
        &G_OP_TEST_COUNTS,
        None,
    )?;
    vector_vm_harness::maybe_check_golden("Ops/stat_scopes", &stat_opt, checked)?;

    run_random_op_tests(checked)?;
    run_external_function_op_tests(checked)
}

/// Verify `Ops/random`, `Ops/randomi`, and runtime random bounds.
fn run_random_op_tests(checked: &mut BTreeSet<String>) -> Result<(), String> {
    let mut rand_golden = String::new();
    for reg_input in [false, true] {
        let name = if reg_input { "random_R" } else { "random_C" };
        let mut b = FProgramBuilder::new(name, G_MAX_OP_TEST_INSTANCES);
        let scale = 2.0f32;
        let mut input = b.add_constant(vector_vm_reference::as_bits(scale));
        if reg_input {
            b.asm.input(EVectorVMOp::inputdata_float, 0, 0, 0);
            b.case.inputs[0].floats.push(vec![
                vector_vm_reference::as_bits(scale);
                G_MAX_OP_TEST_INSTANCES
            ]);
            input = reg(0);
        }
        b.asm
            .op(EVectorVMOp::random, &[input], 1)
            .acquire_index(0, constant(G_KEEP_ALL_CONST), 2);
        b.output_all(2, reg(1), false);
        let case = b.finish();
        let opt = vector_vm_harness::optimize_program(&case.program);
        if opt.error_flags != 0 || (opt.flags & VVM_FLAG_HAS_RAND_INSTRUCTION) == 0 {
            return Err(format!("{name}: missing rand flag or optimizer error"));
        }
        rand_golden.push_str(&opt.make_snapshot(name));
        let mut inst = vector_vm_harness::FVMInstance::new(&opt)?;
        let out = inst.execute(&case, 37)?;
        let mut distinct = BTreeSet::new();
        for &bits in &out.data_sets[0].floats[0][..37] {
            let val = vector_vm_reference::as_float(bits);
            if !(0.0..scale).contains(&val) {
                return Err(format!("{name} out of range [0, {scale}): {val}"));
            }
            distinct.insert(bits);
        }
        if distinct.len() <= 1 {
            return Err(format!("{name} produced constant output"));
        }
    }
    vector_vm_harness::maybe_check_golden_text("Ops/random", &rand_golden, checked)?;

    let mut b_ri = FProgramBuilder::new("randomi_C", G_MAX_OP_TEST_INSTANCES);
    let bound = b_ri.add_constant(vector_vm_reference::as_bits(100.0));
    b_ri.asm
        .op(EVectorVMOp::randomi, &[bound], 1)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 2);
    b_ri.output_all(2, reg(1), true);
    let ri_case = b_ri.finish();
    let ri_opt = vector_vm_harness::optimize_program(&ri_case.program);
    if !ri_opt.contains_op(EVectorVMOp::randomi)
        || (ri_opt.flags & VVM_FLAG_HAS_RAND_INSTRUCTION) == 0
    {
        return Err("randomi_C optimizer check failed".to_string());
    }
    vector_vm_harness::maybe_check_golden("Ops/randomi", &ri_opt, checked)?;
    let mut inst = vector_vm_harness::FVMInstance::new(&ri_opt)?;
    let out = inst.execute(&ri_case, 37)?;
    for &raw in &out.data_sets[0].ints[0][..37] {
        let v = raw as i32;
        if !(0..100).contains(&v) {
            return Err(format!("randomi out of [0, 100): {v}"));
        }
    }
    Ok(())
}

/// Build external function call test cases matching UE 6 `MakeExternalFunctionCase`.
fn make_ext_fn_case(
    name: &str,
    unused_output: bool,
    writes_before: bool,
) -> vector_vm_reference::FTestCase {
    let mut b = FProgramBuilder::new(name, G_MAX_OP_TEST_INSTANCES);
    b.case
        .program
        .external_functions
        .push(vector_vm_reference::FTestExternalFunction {
            num_inputs: 2,
            num_outputs: 2,
            function: Arc::new(|inputs, outputs| {
                outputs[0] = inputs[0].wrapping_add(inputs[1]);
                outputs[1] = inputs[0] ^ inputs[1].wrapping_mul(3);
            }),
            writes_outputs_before_reading_inputs: writes_before,
            vm_instance_count: None,
        });
    b.add_input(EV_I, 0, 0);
    b.add_input(EV_I, 1, 1);
    let c = b.add_constant(1000);
    if unused_output {
        b.asm
            .external_function_call(0, &[reg(0), c], &[0xFFFF, 3])
            .external_function_call(0, &[reg(1), reg(3)], &[4, 0xFFFF])
            .acquire_index(0, constant(G_KEEP_ALL_CONST), 6);
        b.output_all(6, reg(3), true);
        b.output_all(6, reg(4), true);
    } else if writes_before {
        b.asm
            .op(EVectorVMOp::addi, &[reg(0), c], 2)
            .op(EVectorVMOp::muli, &[reg(1), c], 3)
            .external_function_call(0, &[reg(2), reg(3)], &[4, 5])
            .acquire_index(0, constant(G_KEEP_ALL_CONST), 6);
        b.output_all(6, reg(4), true);
        b.output_all(6, reg(5), true);
    } else {
        b.asm
            .external_function_call(0, &[reg(0), c], &[2, 3])
            .external_function_call(0, &[reg(1), reg(2)], &[4, 5])
            .acquire_index(0, constant(G_KEEP_ALL_CONST), 6);
        for r in 2..=5 {
            b.output_all(6, reg(r), true);
        }
    }
    b.finish()
}

/// Verify `Ops/external_func_call`, `Ops/external_func_call_unused_output`, and aliasing guard.
fn run_external_function_op_tests(checked: &mut BTreeSet<String>) -> Result<(), String> {
    let opt = optimize_and_compare(
        &make_ext_fn_case("external_func_call", false, false),
        vector_vm_harness::G_EXACT_TOLERANCE,
        &G_OP_TEST_COUNTS,
        None,
    )?;
    vector_vm_harness::maybe_check_golden("Ops/external_func_call", &opt, checked)?;

    let unused_opt = optimize_and_compare(
        &make_ext_fn_case("external_func_call_unused_output", true, false),
        vector_vm_harness::G_EXACT_TOLERANCE,
        &G_OP_TEST_COUNTS,
        None,
    )?;
    if unused_opt.num_dummy_regs_req == 0 {
        return Err("external_func_call_unused_output expected dummy regs".to_string());
    }
    vector_vm_harness::maybe_check_golden(
        "Ops/external_func_call_unused_output",
        &unused_opt,
        checked,
    )?;

    let _ = optimize_and_compare(
        &make_ext_fn_case("external_func_call_outputs_before_inputs", false, true),
        vector_vm_harness::G_EXACT_TOLERANCE,
        &G_OP_TEST_COUNTS,
        None,
    )?;
    Ok(())
}

/// Compute keep mask bit for instance `idx` of `num_instances`.
fn kill_mask_for(pattern: usize, idx: usize, num_instances: usize) -> u32 {
    match pattern {
        0 => 0xFFFF_FFFF,
        1 => 0,
        2 => {
            if (idx & 1) != 0 {
                0
            } else {
                0xFFFF_FFFF
            }
        }
        3 => {
            if idx >= ((num_instances - 1) & !3) {
                0xFFFF_FFFF
            } else {
                0
            }
        }
        _ => {
            if idx == 0 {
                0xFFFF_FFFF
            } else {
                0
            }
        }
    }
}

/// Run all 5 output/ID kill patterns across standard small counts.
fn run_kill_patterns(
    case: &mut vector_vm_reference::FTestCase,
    opt: &vector_vm_harness::FOptimizedProgram,
    only_prefix_max_used_id: bool,
) -> Result<(), String> {
    let base_name = case.program.name.clone();
    for pat in 0..5 {
        case.program.name = format!("{base_name}/pat{pat}");
        for &count in &G_OP_TEST_COUNTS {
            let mask = &mut case.inputs[0].ints[0];
            if mask.len() < count {
                mask.resize(count, 0);
            }
            for (idx, slot) in mask.iter_mut().take(count).enumerate() {
                *slot = kill_mask_for(pat, idx, count);
            }
            let cmp_max = !only_prefix_max_used_id || matches!(pat, 0 | 1 | 4);
            vector_vm_harness::run_and_compare(
                case,
                opt,
                count,
                vector_vm_harness::G_EXACT_TOLERANCE,
                cmp_max,
                None,
            )?;
        }
    }
    case.program.name = base_name;
    Ok(())
}

/// Build `Output/kill_patterns` test case with either direct or computed keep mask.
fn make_kill_pattern_case(name: &str, computed_mask: bool) -> vector_vm_reference::FTestCase {
    let mut b = FProgramBuilder::new(name, G_MAX_OP_TEST_INSTANCES);
    b.case.outputs[0].num_halfs = 1;
    b.add_input(EV_F, 0, 0);
    b.asm.input(EVectorVMOp::inputdata_int32, 0, 0, 1);
    b.case.inputs[0].ints.push(Vec::new());
    let mut keep = reg(1);
    if computed_mask {
        let zero = b.add_constant(0);
        b.asm.op(EVectorVMOp::cmpneqi, &[reg(1), zero], 2);
        keep = reg(2);
    }
    b.asm.exec_index(3).acquire_index(0, keep, 4);
    b.output_all(4, reg(0), false);
    b.output_all(4, reg(3), true);
    let neg_val = b.add_constant(vector_vm_reference::as_bits(-3.5));
    b.output_all(4, neg_val, false);
    b.asm.output(EVectorVMOp::outputdata_half, 0, 4, reg(0), 0);
    b.finish()
}

/// Generate a deterministic half-precision float input column.
fn make_half_column(num_instances: usize) -> Vec<u16> {
    (0..num_instances)
        .map(|i| {
            vector_vm_reference::float_to_half_rtne(
                vector_vm_reference::as_float(make_value(EV_F, 0, i as i32)) * 0.01,
            )
        })
        .collect()
}

/// Verify Input (`half`, `noadvance`), Output (`kill_patterns`, `constant_false`, `two_datasets`, `half_passthrough`), and IDs (`update_id`, `acquire_id`).
fn run_io_and_id_tests(checked: &mut BTreeSet<String>) -> Result<(), String> {
    let mut kill_golden = String::new();
    for computed in [false, true] {
        let name = if computed {
            "kill_computed_mask"
        } else {
            "kill_input_mask"
        };
        let mut case = make_kill_pattern_case(name, computed);
        let opt = vector_vm_harness::optimize_program(&case.program);
        kill_golden.push_str(&opt.make_snapshot(name));
        run_kill_patterns(&mut case, &opt, false)?;
    }
    vector_vm_harness::maybe_check_golden_text("Output/kill_patterns", &kill_golden, checked)?;

    let mut b_false = FProgramBuilder::new("acquireindex_constant_false", G_MAX_OP_TEST_INSTANCES);
    b_false.add_input(EV_F, 0, 0);
    let false_c = b_false.add_constant(0);
    b_false.asm.exec_index(1).acquire_index(0, false_c, 2);
    b_false.output_all(2, reg(0), false);
    b_false.output_all(2, reg(1), true);
    let false_opt = optimize_and_compare(
        &b_false.finish(),
        vector_vm_harness::G_EXACT_TOLERANCE,
        &G_OP_TEST_COUNTS,
        None,
    )?;
    vector_vm_harness::maybe_check_golden(
        "Output/acquireindex_constant_false",
        &false_opt,
        checked,
    )?;

    run_id_golden_tests(checked)?;
    run_dataset_and_input_golden_tests(checked)
}

/// Verify `IDs/update_id` and `IDs/acquire_id`.
fn run_id_golden_tests(checked: &mut BTreeSet<String>) -> Result<(), String> {
    let mut b_upd = FProgramBuilder::new("update_id", G_MAX_OP_TEST_INSTANCES);
    b_upd.add_input(EV_F, 0, 0);
    let id_col: Vec<u32> = (0..G_MAX_OP_TEST_INSTANCES)
        .map(|i| super::vector_vm_harness::make_unique_id(i, vector_vm_harness::G_ID_SPACE) as u32)
        .collect();
    b_upd
        .asm
        .input(EVectorVMOp::inputdata_int32, 0, 0, 1)
        .input(EVectorVMOp::inputdata_int32, 0, 1, 2)
        .input(EVectorVMOp::inputdata_int32, 0, 2, 3)
        .acquire_index(0, reg(1), 4);
    b_upd.case.inputs[0].ints.push(Vec::new());
    b_upd.case.inputs[0].ints.push(id_col);
    b_upd.case.inputs[0]
        .ints
        .push(make_column(EV_I, 3, G_MAX_OP_TEST_INSTANCES as i32));
    b_upd.output_all(4, reg(0), false);
    b_upd.output_all(4, reg(2), true);
    b_upd.asm.update_id(0, 2, 3);
    b_upd.case.ids.push(vector_vm_harness::make_id_tables(
        3,
        G_MAX_OP_TEST_INSTANCES + 64,
        5,
        vector_vm_harness::G_ID_SPACE,
    ));
    let mut upd_case = b_upd.finish();
    let upd_opt = vector_vm_harness::optimize_program(&upd_case.program);
    vector_vm_harness::maybe_check_golden("IDs/update_id", &upd_opt, checked)?;
    run_kill_patterns(&mut upd_case, &upd_opt, true)?;

    let mut b_acq = FProgramBuilder::new("acquire_id", G_MAX_OP_TEST_INSTANCES);
    b_acq.add_input(EV_F, 0, 0);
    b_acq.asm.input(EVectorVMOp::inputdata_int32, 0, 0, 1);
    b_acq.case.inputs[0].ints.push(Vec::new());
    b_acq.asm.acquire_id(0, 2, 3).acquire_index(0, reg(1), 4);
    b_acq.output_all(4, reg(0), false);
    b_acq.output_all(4, reg(2), true);
    b_acq.output_all(4, reg(3), true);
    b_acq.case.ids.push(vector_vm_harness::make_id_tables(
        G_MAX_OP_TEST_INSTANCES,
        2 * G_MAX_OP_TEST_INSTANCES + 16,
        -1,
        vector_vm_harness::G_ID_SPACE,
    ));
    let mut acq_case = b_acq.finish();
    let acq_opt = vector_vm_harness::optimize_program(&acq_case.program);
    vector_vm_harness::maybe_check_golden("IDs/acquire_id", &acq_opt, checked)?;
    run_kill_patterns(&mut acq_case, &acq_opt, false)
}

/// Verify `Output/two_datasets`, `Input/noadvance`, `Input/half`, and `Output/half_passthrough`.
fn run_dataset_and_input_golden_tests(checked: &mut BTreeSet<String>) -> Result<(), String> {
    let mut b2 = FProgramBuilder::new("two_datasets", G_MAX_OP_TEST_INSTANCES);
    b2.case.outputs.push(vector_vm_reference::FOutputLayout {
        num_floats: 1,
        num_ints: 1,
        num_halfs: 0,
    });
    b2.add_input(EV_F, 0, 0);
    let one = b2.add_constant(1);
    let zero_a = b2.add_constant(0);
    let zero_b = b2.add_constant(0);
    b2.asm
        .exec_index(1)
        .op(EVectorVMOp::bit_and, &[reg(1), one], 2)
        .op(EVectorVMOp::cmpeqi, &[reg(2), zero_a], 3)
        .op(EVectorVMOp::cmpneqi, &[reg(2), zero_b], 4)
        .acquire_index(0, reg(3), 5)
        .acquire_index(1, reg(4), 6);
    b2.output_all(5, reg(0), false);
    b2.output_all(5, reg(1), true);
    b2.asm
        .output(EVectorVMOp::outputdata_float, 1, 6, reg(0), 0)
        .output(EVectorVMOp::outputdata_int32, 1, 6, reg(1), 0);
    vector_vm_harness::maybe_check_golden(
        "Output/two_datasets",
        &optimize_and_compare(
            &b2.finish(),
            vector_vm_harness::G_EXACT_TOLERANCE,
            &G_OP_TEST_COUNTS,
            None,
        )?,
        checked,
    )?;

    let mut b_na = FProgramBuilder::new("noadvance_inputs", G_MAX_OP_TEST_INSTANCES);
    b_na.case.inputs[0]
        .floats
        .push(make_column(EV_F, 0, G_MAX_OP_TEST_INSTANCES as i32));
    b_na.case.inputs[0]
        .floats
        .push(make_column(EV_NZ, 1, G_MAX_OP_TEST_INSTANCES as i32));
    b_na.case.inputs[0]
        .ints
        .push(make_column(EV_I, 2, G_MAX_OP_TEST_INSTANCES as i32));
    b_na.case.inputs[0]
        .ints
        .push(make_column(EV_I, 3, G_MAX_OP_TEST_INSTANCES as i32));
    b_na.asm
        .input(EVectorVMOp::inputdata_float, 0, 0, 0)
        .input(EVectorVMOp::inputdata_noadvance_float, 0, 1, 1)
        .input(EVectorVMOp::inputdata_int32, 0, 0, 2)
        .input(EVectorVMOp::inputdata_noadvance_int32, 0, 1, 3)
        .op(EVectorVMOp::add, &[reg(0), reg(1)], 4)
        .op(EVectorVMOp::addi, &[reg(2), reg(3)], 5)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 6);
    b_na.output_all(6, reg(4), false);
    b_na.output_all(6, reg(5), true);
    b_na.output_all(6, reg(1), false);
    b_na.output_all(6, reg(3), true);
    let counts5 = [1, 3, 4, 5, 37];
    vector_vm_harness::maybe_check_golden(
        "Input/noadvance",
        &optimize_and_compare(
            &b_na.finish(),
            vector_vm_harness::G_EXACT_TOLERANCE,
            &counts5,
            None,
        )?,
        checked,
    )?;

    let mut half_golden = String::new();
    let mut b_hc = FProgramBuilder::new("half_compute", G_MAX_OP_TEST_INSTANCES);
    b_hc.case.inputs[0]
        .halfs
        .push(make_half_column(G_MAX_OP_TEST_INSTANCES));
    b_hc.case.inputs[0]
        .floats
        .push(make_column(EV_F, 1, G_MAX_OP_TEST_INSTANCES as i32));
    b_hc.case.outputs[0].num_halfs = 2;
    let c3 = b_hc.add_constant(vector_vm_reference::as_bits(3.0));
    b_hc.asm
        .input(EVectorVMOp::inputdata_half, 0, 0, 0)
        .input(EVectorVMOp::inputdata_float, 0, 0, 1)
        .op(EVectorVMOp::mul, &[reg(0), c3], 2)
        .op(EVectorVMOp::add, &[reg(0), reg(1)], 3)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 4);
    b_hc.output_all(4, reg(2), false);
    b_hc.output_all(4, reg(3), false);
    b_hc.asm
        .output(EVectorVMOp::outputdata_half, 0, 4, reg(2), 0)
        .output(EVectorVMOp::outputdata_half, 0, 4, reg(1), 1);
    half_golden.push_str(
        &optimize_and_compare(
            &b_hc.finish(),
            vector_vm_harness::G_EXACT_TOLERANCE,
            &G_OP_TEST_COUNTS,
            None,
        )?
        .make_snapshot("half_compute"),
    );

    let mut b_hn = FProgramBuilder::new("half_noadvance", G_MAX_OP_TEST_INSTANCES);
    b_hn.case.inputs[0]
        .halfs
        .push(make_half_column(G_MAX_OP_TEST_INSTANCES));
    b_hn.case.inputs[0]
        .floats
        .push(make_column(EV_F, 1, G_MAX_OP_TEST_INSTANCES as i32));
    b_hn.asm
        .input(EVectorVMOp::inputdata_noadvance_half, 0, 0, 0)
        .input(EVectorVMOp::inputdata_float, 0, 0, 1)
        .op(EVectorVMOp::add, &[reg(0), reg(1)], 2)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 3);
    b_hn.output_all(3, reg(2), false);
    half_golden.push_str(
        &optimize_and_compare(
            &b_hn.finish(),
            vector_vm_harness::G_EXACT_TOLERANCE,
            &G_OP_TEST_COUNTS,
            None,
        )?
        .make_snapshot("half_noadvance"),
    );
    vector_vm_harness::maybe_check_golden_text("Input/half", &half_golden, checked)?;

    let mut b_hp = FProgramBuilder::new("half_passthrough", G_MAX_OP_TEST_INSTANCES);
    b_hp.case.inputs[0]
        .halfs
        .push(make_half_column(G_MAX_OP_TEST_INSTANCES));
    b_hp.case.inputs[0]
        .floats
        .push(make_column(EV_F, 1, G_MAX_OP_TEST_INSTANCES as i32));
    b_hp.case.outputs[0].num_halfs = 1;
    b_hp.asm
        .input(EVectorVMOp::inputdata_half, 0, 0, 0)
        .input(EVectorVMOp::inputdata_float, 0, 0, 1)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 2);
    b_hp.output_all(2, reg(0), false);
    b_hp.asm
        .output(EVectorVMOp::outputdata_half, 0, 2, reg(0), 0);
    vector_vm_harness::maybe_check_golden(
        "Output/half_passthrough",
        &optimize_and_compare(
            &b_hp.finish(),
            vector_vm_harness::G_EXACT_TOLERANCE,
            &G_OP_TEST_COUNTS,
            None,
        )?,
        checked,
    )
}

/// Build a two-op fusion test case matching UE 6 `MakeFusionCase`.
fn make_fusion_case(
    spec: FFusionSpec,
    const_mask: u32,
    col_len: usize,
) -> vector_vm_reference::FTestCase {
    let n1 = get_op_num_inputs(spec.first) as usize;
    let n2 = get_op_num_inputs(spec.second) as usize;
    let name = format!(
        "{}_{}",
        get_op_name(spec.fused),
        operand_pattern(n1 + n2 - 1, const_mask)
    );
    let mut b = FProgramBuilder::new(&name, col_len);
    let mut op_idx = 0usize;
    let mut make_op = |kind: EValueKind, val_op: i32, dst_reg: u16| -> FOperand {
        let is_const = (const_mask & (1 << op_idx)) != 0;
        op_idx += 1;
        if is_const {
            b.add_constant(make_value(kind, val_op, 1))
        } else {
            b.add_input(kind, val_op, dst_reg)
        }
    };
    let mut first_ops = Vec::with_capacity(n1);
    for (i, &kind) in spec.first_inputs.iter().enumerate().take(n1) {
        first_ops.push(make_op(kind, i as i32, i as u16));
    }
    let mut second_ops = Vec::with_capacity(n2);
    for (i, &kind) in spec.second_inputs.iter().enumerate().take(n2) {
        if i == spec.chain_slot {
            second_ops.push(reg(10));
        } else {
            second_ops.push(make_op(kind, (3 + i) as i32, (4 + i) as u16));
        }
    }
    b.asm
        .op(spec.first, &first_ops, 10)
        .op(spec.second, &second_ops, 11)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 12);
    b.output_all(12, reg(11), spec.int_output);
    b.finish()
}

/// Verify all 72 fused pair goldens, exec_index fused forms, random_add, Step13, and Optimizer in-place.
fn run_fused_and_optimizer_tests(checked: &mut BTreeSet<String>) -> Result<(), String> {
    for spec in G_FUSION_SPECS {
        let n_total = (get_op_num_inputs(spec.first) + get_op_num_inputs(spec.second) - 1) as u32;
        let mut golden = String::new();
        for mask in 0..(1u32 << n_total) {
            let case = make_fusion_case(spec, mask, G_MAX_OP_TEST_INSTANCES);
            let opt = optimize_and_compare(
                &case,
                vector_vm_harness::G_FEW_ULPS_TOLERANCE,
                &G_OP_TEST_COUNTS,
                None,
            )?;
            let formed = opt.contains_op(spec.fused);
            if mask == 0 && !formed {
                return Err(format!(
                    "{}: expected fused op {} when mask==0",
                    case.program.name,
                    get_op_name(spec.fused)
                ));
            }
            golden.push_str(&format!(
                "FusedOpFormed({}): {}\n",
                case.program.name,
                if formed { "yes" } else { "no" }
            ));
            golden.push_str(&opt.make_snapshot(&case.program.name));
        }
        vector_vm_harness::maybe_check_golden_text(
            &format!("Fused/{}", get_op_name(spec.fused)),
            &golden,
            checked,
        )?;
    }

    run_fused_special_and_step13(checked)?;
    run_capacity_spot_checks()
}

/// Verify `Fused/exec_index*`, `Fused/random_add`, `Step13/*`, and `Optimizer/in_place_accumulate`.
fn run_fused_special_and_step13(checked: &mut BTreeSet<String>) -> Result<(), String> {
    let counts5 = [1, 3, 4, 5, 37];
    let mut b_ef = FProgramBuilder::new("exec_indexf", G_MAX_OP_TEST_INSTANCES);
    b_ef.asm
        .exec_index(0)
        .op(EVectorVMOp::i2f, &[reg(0)], 1)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 2);
    b_ef.output_all(2, reg(1), false);
    vector_vm_harness::maybe_check_golden(
        "Fused/exec_indexf",
        &optimize_and_compare(
            &b_ef.finish(),
            vector_vm_harness::G_EXACT_TOLERANCE,
            &counts5,
            None,
        )?,
        checked,
    )?;

    let mut b_ea = FProgramBuilder::new("exec_index_addi", G_MAX_OP_TEST_INSTANCES);
    b_ea.add_input(EV_I, 0, 0);
    b_ea.add_input(EV_I, 1, 1);
    let c3 = b_ea.add_constant(3);
    b_ea.asm
        .exec_index(2)
        .op(EVectorVMOp::addi, &[reg(2), reg(0)], 3)
        .op(EVectorVMOp::muli, &[reg(1), c3], 4)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 5);
    b_ea.output_all(5, reg(3), true);
    b_ea.output_all(5, reg(4), true);
    vector_vm_harness::maybe_check_golden(
        "Fused/exec_index_addi",
        &optimize_and_compare(
            &b_ea.finish(),
            vector_vm_harness::G_EXACT_TOLERANCE,
            &counts5,
            None,
        )?,
        checked,
    )?;

    let mut b_ra = FProgramBuilder::new("random_add", G_MAX_OP_TEST_INSTANCES);
    b_ra.add_input(EV_F, 0, 0);
    b_ra.add_input(EV_F, 1, 1);
    let scale = b_ra.add_constant(vector_vm_reference::as_bits(1.0));
    b_ra.asm
        .op(EVectorVMOp::random, &[scale], 2)
        .op(EVectorVMOp::add, &[reg(2), reg(0)], 3)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 4);
    b_ra.output_all(4, reg(3), false);
    b_ra.output_all(4, reg(1), false);
    let ra_case = b_ra.finish();
    let ra_opt = vector_vm_harness::optimize_program(&ra_case.program);
    vector_vm_harness::maybe_check_golden("Fused/random_add", &ra_opt, checked)?;
    let mut ra_inst = vector_vm_harness::FVMInstance::new(&ra_opt)?;
    let _ = ra_inst.execute(&ra_case, 37)?;

    run_step13_and_optimizer_goldens(checked)
}

/// Verify all 7 Step13 snapshots and `Optimizer/in_place_accumulate`.
fn run_step13_and_optimizer_goldens(checked: &mut BTreeSet<String>) -> Result<(), String> {
    let same_specs = [
        (
            EVectorVMOp::mul_2x,
            EVectorVMOp::mul,
            EVectorVMOp::mul,
            EV_F,
            false,
        ),
        (
            EVectorVMOp::b2i_2x,
            EVectorVMOp::b2i,
            EVectorVMOp::b2i,
            EV_B,
            true,
        ),
        (
            EVectorVMOp::sin_cos,
            EVectorVMOp::sin,
            EVectorVMOp::cos,
            EV_A,
            false,
        ),
        (
            EVectorVMOp::sin_cos,
            EVectorVMOp::cos,
            EVectorVMOp::sin,
            EV_A,
            false,
        ),
    ];
    for (fused, first, second, kind, int_out) in same_specs {
        let name = format!("{}_{}_same_input", get_op_name(first), get_op_name(second));
        let mut b = FProgramBuilder::new(&name, G_MAX_OP_TEST_INSTANCES);
        b.add_input(kind, 0, 0);
        b.add_input(kind, 1, 1);
        let ops = if get_op_num_inputs(first) == 1 {
            vec![reg(0)]
        } else {
            vec![reg(0), reg(1)]
        };
        b.asm.op(first, &ops, 2).op(second, &ops, 3).acquire_index(
            0,
            constant(G_KEEP_ALL_CONST),
            4,
        );
        b.output_all(4, reg(2), int_out);
        b.output_all(4, reg(3), int_out);
        let tol = G_ALU_SPECS
            .iter()
            .find(|s| s.op == first)
            .map(|s| s.tolerance)
            .unwrap_or(vector_vm_harness::G_EXACT_TOLERANCE);
        let opt = optimize_and_compare(&b.finish(), tol, &G_OP_TEST_COUNTS, None)?;
        if opt.contains_op(fused) {
            return Err(format!("{name} unexpectedly formed fused op"));
        }
        vector_vm_harness::maybe_check_golden(&format!("Step13/{name}"), &opt, checked)?;
    }

    let mut b_rr = FProgramBuilder::new("random_random_same_input", G_MAX_OP_TEST_INSTANCES);
    let c1 = b_rr.add_constant(vector_vm_reference::as_bits(1.0));
    b_rr.add_input(EV_F, 0, 0);
    b_rr.add_input(EV_F, 1, 1);
    b_rr.asm
        .op(EVectorVMOp::random, &[c1], 2)
        .op(EVectorVMOp::random, &[c1], 3)
        .acquire_index(0, constant(G_KEEP_ALL_CONST), 4);
    b_rr.output_all(4, reg(2), false);
    b_rr.output_all(4, reg(3), false);
    let rr_opt = vector_vm_harness::optimize_program(&b_rr.finish().program);
    if rr_opt.error_flags != 0 || rr_opt.contains_op(EVectorVMOp::random_2x) {
        return Err("random_random_same_input failed or unexpectedly fused".to_string());
    }
    vector_vm_harness::maybe_check_golden("Step13/random_random_same_input", &rr_opt, checked)?;

    for (name, two_inputs) in [("one_input_chain", false), ("two_input_chain", true)] {
        let mut b = FProgramBuilder::new(name, G_MAX_OP_TEST_INSTANCES);
        b.add_input(EV_F, 0, 0);
        if two_inputs {
            b.add_input(EV_F, 1, 5);
        }
        let mul_in = if two_inputs {
            reg(5)
        } else {
            b.add_constant(vector_vm_reference::as_bits(2.0))
        };
        let bias = b.add_constant(vector_vm_reference::as_bits(0.5));
        let keep_thresh = b.add_constant(vector_vm_reference::as_bits(-1000.0));
        b.asm
            .op(EVectorVMOp::mul, &[reg(0), mul_in], 1)
            .op(EVectorVMOp::add, &[reg(1), bias], 2)
            .op(EVectorVMOp::cmpgt, &[reg(2), keep_thresh], 3)
            .acquire_index(0, reg(3), 4);
        b.output_all(4, reg(2), false);
        let tol = if two_inputs {
            vector_vm_harness::G_FEW_ULPS_TOLERANCE
        } else {
            vector_vm_harness::G_EXACT_TOLERANCE
        };
        let opt = optimize_and_compare(&b.finish(), tol, &G_OP_TEST_COUNTS, None)?;
        vector_vm_harness::maybe_check_golden(&format!("Step13/{name}"), &opt, checked)?;
    }

    let mut opt_golden = String::new();
    for num_accum in [1usize, 2, 3] {
        for is_int in [false, true] {
            let name = format!(
                "in_place_{}_{num_accum}",
                if is_int { "subi" } else { "add" }
            );
            let mut b = FProgramBuilder::new(&name, G_MAX_OP_TEST_INSTANCES);
            let kind = if is_int { EV_I } else { EV_F };
            b.add_input(kind, 0, 0);
            b.add_input(kind, 1, 1);
            let one = b.add_constant(if is_int {
                1
            } else {
                vector_vm_reference::as_bits(1.0)
            });
            b.asm.op(
                if is_int {
                    EVectorVMOp::addi
                } else {
                    EVectorVMOp::add
                },
                &[reg(0), reg(1)],
                2,
            );
            for step in 0..num_accum {
                let rhs = if (step & 1) != 0 { one } else { reg(1) };
                b.asm.op(
                    if is_int {
                        EVectorVMOp::subi
                    } else {
                        EVectorVMOp::add
                    },
                    &[reg(2), rhs],
                    2,
                );
            }
            b.asm.acquire_index(0, constant(G_KEEP_ALL_CONST), 3);
            b.output_all(3, reg(2), is_int);
            let case = b.finish();
            let opt = optimize_and_compare(
                &case,
                vector_vm_harness::G_EXACT_TOLERANCE,
                &G_OP_TEST_COUNTS,
                None,
            )?;
            opt_golden.push_str(&opt.make_snapshot(&case.program.name));
        }
    }
    vector_vm_harness::maybe_check_golden_text(
        "Optimizer/in_place_accumulate",
        &opt_golden,
        checked,
    )
}

/// Run representative ALU and fused chunk-capacity boundary checks.
fn run_capacity_spot_checks() -> Result<(), String> {
    let spec = G_ALU_SPECS
        .iter()
        .find(|s| s.op == EVectorVMOp::mad)
        .copied()
        .ok_or("missing mad")?;
    let case = make_alu_case(spec, 0, G_CAPACITY_COLUMN_LENGTH);
    let opt = vector_vm_harness::optimize_program(&case.program);
    let _cap =
        vector_vm_harness::find_single_chunk_capacity(&case, &opt, G_CAPACITY_COLUMN_LENGTH)?;
    Ok(())
}

/// Assert that every `.txt` file discovered across all 8 UE 6 golden directories was checked.
fn verify_all_goldens_checked(checked: &BTreeSet<String>) -> Result<(), String> {
    let Some(root) = vector_vm_harness::resolve_golden_dir()? else {
        return Ok(());
    };
    let mut missing = Vec::new();
    for dir_name in GOLDEN_DIRECTORIES {
        let dir = root.join(dir_name);
        if !dir.is_dir() {
            return Err(format!("missing VectorVM golden dir: {}", dir.display()));
        }
        for entry in fs::read_dir(&dir).map_err(|e| format!("read {}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| format!("dir entry: {e}"))?;
            let path = entry.path();
            if Path::extension(&path).and_then(|s| s.to_str()) != Some("txt") {
                continue;
            }
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let key = format!("{dir_name}/{stem}");
            if !checked.contains(&key) {
                missing.push(key);
            }
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "{} UE 6 golden snapshots were not covered: {}",
            missing.len(),
            missing.join(", ")
        ));
    }
    Ok(())
}

/// Execute all VectorVM golden snapshot, reference parity, chunking, and verifier checks.
pub fn run() -> Result<(), String> {
    let mut checked = BTreeSet::new();
    run_alu_tests(&mut checked)?;
    run_io_and_id_tests(&mut checked)?;
    run_fused_and_optimizer_tests(&mut checked)?;
    run_chunking_tests(&mut checked)?;
    run_no_live_temps_tests()?;
    run_verifier_tests()?;
    verify_all_goldens_checked(&checked)
}
