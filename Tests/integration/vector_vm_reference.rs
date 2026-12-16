use niagara::vector_vm::{EVectorVMOp, get_op_name, op_from_u8, op_num_inputs};
use std::sync::Arc;
use std::sync::atomic::AtomicI32;

const TRUE_MASK: u32 = 0xFFFF_FFFF;
const DIV_EPSILON: f32 = 1.0e-8;

/// External function callback invoked per scalar instance during reference and VM tests.
pub type ScalarExtFn = Arc<dyn Fn(&[u32], &mut [u32]) + Send + Sync>;

/// External function definition shared between the reference interpreter and the VM harness.
#[derive(Clone)]
pub struct FTestExternalFunction {
    pub num_inputs: i32,
    pub num_outputs: i32,
    pub function: ScalarExtFn,
    pub writes_outputs_before_reading_inputs: bool,
    pub vm_instance_count: Option<Arc<AtomicI32>>,
}

/// Compiler-format VectorVM program paired with constants and bound external functions.
#[derive(Clone, Default)]
pub struct FTestProgram {
    pub name: String,
    pub bytecode: Vec<u8>,
    pub constants: Vec<u32>,
    pub external_functions: Vec<FTestExternalFunction>,
}

/// Column buffers of a single data set separated by VectorVM register type.
#[derive(Clone, Default)]
pub struct FDataSetBuffers {
    pub floats: Vec<Vec<u32>>,
    pub ints: Vec<Vec<u32>>,
    pub halfs: Vec<Vec<u16>>,
}

/// Output column counts of one data set.
#[derive(Clone, Copy, Default)]
pub struct FOutputLayout {
    pub num_floats: usize,
    pub num_ints: usize,
    pub num_halfs: usize,
}

/// Persistent-ID tables tracked per data set during execution and verification.
#[derive(Clone, Default)]
pub struct FIDTables {
    pub enabled: bool,
    pub id_table: Vec<i32>,
    pub free_id_table: Vec<i32>,
    pub spawned_ids_table: Vec<i32>,
    pub num_free_ids: i32,
    pub num_spawned_ids: i32,
    pub max_used_id: i32,
    pub id_acquire_tag: i32,
}

/// Captured outputs and ID table states produced by either interpreter or VM execution.
#[derive(Clone, Default)]
pub struct FTestOutput {
    pub data_sets: Vec<FDataSetBuffers>,
    pub num_output_instances: Vec<usize>,
    pub num_instances: usize,
    pub ids: Vec<FIDTables>,
}

/// Complete VectorVM test input case shared between reference execution and VM execution.
#[derive(Clone, Default)]
pub struct FTestCase {
    pub program: FTestProgram,
    pub inputs: Vec<FDataSetBuffers>,
    pub outputs: Vec<FOutputLayout>,
    pub ids: Vec<FIDTables>,
}

/// Reinterpret a float as raw IEEE-754 bits.
pub fn as_bits(value: f32) -> u32 {
    value.to_bits()
}

/// Reinterpret raw IEEE-754 bits as an f32.
pub fn as_float(bits: u32) -> f32 {
    f32::from_bits(bits)
}

/// Convert an f32 to IEEE 754 binary16 with round-to-nearest-even semantics.
pub fn float_to_half_rtne(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let abs = bits & 0x7FFF_FFFF;
    if abs > 0x7F80_0000 {
        return sign | 0x7E00;
    }
    if abs >= 0x477F_F000 {
        return sign | 0x7C00;
    }
    if abs < 0x3880_0000 {
        let scaled = f32::from_bits(abs) * 16_777_216.0;
        let mantissa = scaled.round_ties_even() as u16;
        return sign | mantissa;
    }
    let exponent = (abs >> 23) - 112;
    let mantissa = abs & 0x7F_FFFF;
    let mut half = ((exponent << 10) | (mantissa >> 13)) as u16;
    let remainder = mantissa & 0x1FFF;
    if remainder > 0x1000 || (remainder == 0x1000 && (half & 1) != 0) {
        half += 1;
    }
    sign | half
}

/// Expand an IEEE 754 binary16 bit pattern to an f32.
pub fn half_to_float(value: u16) -> f32 {
    let sign = u32::from(value & 0x8000) << 16;
    let exponent = u32::from((value >> 10) & 0x1F);
    let mantissa = u32::from(value & 0x03FF);
    if exponent == 0 {
        let mag = (mantissa as f32) / 16_777_216.0;
        return if sign != 0 { -mag } else { mag };
    }
    if exponent == 31 {
        return f32::from_bits(sign | 0x7F80_0000 | (mantissa << 13));
    }
    f32::from_bits(sign | ((exponent + 112) << 23) | (mantissa << 13))
}

#[derive(Clone, Copy)]
struct FRefOperand {
    is_constant: bool,
    is_valid: bool,
    index: u16,
}

impl Default for FRefOperand {
    fn default() -> Self {
        Self {
            is_constant: false,
            is_valid: true,
            index: 0,
        }
    }
}

struct FRefInstruction {
    op: EVectorVMOp,
    data_set: u16,
    aux: u16,
    inputs: Vec<FRefOperand>,
    outputs: Vec<u16>,
}

struct ByteReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> ByteReader<'a> {
    /// Create a cursor over compiler bytecode.
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    /// Read one unsigned byte and advance.
    fn read_u8(&mut self) -> Option<u8> {
        let value = *self.bytes.get(self.offset)?;
        self.offset += 1;
        Some(value)
    }

    /// Read one little-endian 16-bit integer and advance.
    fn read_u16(&mut self) -> Option<u16> {
        let lo = *self.bytes.get(self.offset)?;
        let hi = *self.bytes.get(self.offset + 1)?;
        self.offset += 2;
        Some(u16::from_le_bytes([lo, hi]))
    }
}

/// Return true if `op` uses the plain compiler ALU encoding.
fn is_plain_alu_op(op: EVectorVMOp) -> bool {
    let code = op as u8;
    let add = EVectorVMOp::add as u8;
    let b2i = EVectorVMOp::b2i as u8;
    (code >= add && code <= b2i)
        || op == EVectorVMOp::noise2D
        || op == EVectorVMOp::noise3D
        || op == EVectorVMOp::fasi
        || op == EVectorVMOp::iasf
}

/// Decode a constant byte offset into a constant-table index operand.
fn make_const_operand(byte_offset: u16) -> Result<FRefOperand, String> {
    if (byte_offset & 3) != 0 {
        return Err(format!(
            "constant offset {byte_offset} is not 4-byte aligned"
        ));
    }
    Ok(FRefOperand {
        is_constant: true,
        is_valid: true,
        index: byte_offset >> 2,
    })
}

/// Decode one compiler-format bytecode instruction.
fn decode_instruction(
    reader: &mut ByteReader<'_>,
    program: &FTestProgram,
) -> Result<(FRefInstruction, bool), String> {
    let ins_offset = reader.offset;
    let Some(op_byte) = reader.read_u8() else {
        return Err(format!("truncated opcode at {ins_offset}"));
    };
    let op = op_from_u8(op_byte).filter(|v| *v != EVectorVMOp::NumOpcodes);
    let Some(op) = op else {
        return Err(format!("bad opcode {op_byte} at {ins_offset}"));
    };
    let mut ins = FRefInstruction {
        op,
        data_set: 0,
        aux: 0,
        inputs: Vec::new(),
        outputs: Vec::new(),
    };
    if is_plain_alu_op(op) {
        let mask = reader
            .read_u8()
            .ok_or_else(|| format!("truncated instruction {} at {ins_offset}", get_op_name(op)))?;
        let num_inputs = op_num_inputs(op) as usize;
        for input_idx in 0..num_inputs {
            let value = reader.read_u16().ok_or_else(|| {
                format!("truncated instruction {} at {ins_offset}", get_op_name(op))
            })?;
            if (mask & (1 << input_idx)) != 0 {
                ins.inputs.push(make_const_operand(value)?);
            } else {
                ins.inputs.push(FRefOperand {
                    index: value,
                    ..FRefOperand::default()
                });
            }
        }
        let out_reg = reader
            .read_u16()
            .ok_or_else(|| format!("truncated instruction {} at {ins_offset}", get_op_name(op)))?;
        ins.outputs.push(out_reg);
        return Ok((ins, false));
    }
    decode_special_instruction(reader, program, ins_offset, &mut ins)
}

/// Decode non-ALU compiler-format instructions.
fn decode_special_instruction(
    reader: &mut ByteReader<'_>,
    program: &FTestProgram,
    ins_offset: usize,
    ins: &mut FRefInstruction,
) -> Result<(FRefInstruction, bool), String> {
    let trunc = || {
        format!(
            "truncated instruction {} at {ins_offset}",
            get_op_name(ins.op)
        )
    };
    let mut saw_done = false;
    match ins.op {
        EVectorVMOp::done => saw_done = true,
        EVectorVMOp::inputdata_float
        | EVectorVMOp::inputdata_int32
        | EVectorVMOp::inputdata_half
        | EVectorVMOp::inputdata_noadvance_float
        | EVectorVMOp::inputdata_noadvance_int32
        | EVectorVMOp::inputdata_noadvance_half => {
            ins.data_set = reader.read_u16().ok_or_else(trunc)?;
            ins.aux = reader.read_u16().ok_or_else(trunc)?;
            ins.outputs.push(reader.read_u16().ok_or_else(trunc)?);
        }
        EVectorVMOp::outputdata_float
        | EVectorVMOp::outputdata_int32
        | EVectorVMOp::outputdata_half => {
            let const_flag = reader.read_u8().ok_or_else(trunc)?;
            ins.data_set = reader.read_u16().ok_or_else(trunc)?;
            let idx_reg = reader.read_u16().ok_or_else(trunc)?;
            ins.inputs.push(FRefOperand {
                index: idx_reg,
                ..FRefOperand::default()
            });
            let src_val = reader.read_u16().ok_or_else(trunc)?;
            let src = if (const_flag & 1) != 0 {
                make_const_operand(src_val)?
            } else {
                FRefOperand {
                    index: src_val,
                    ..FRefOperand::default()
                }
            };
            ins.inputs.push(src);
            ins.aux = reader.read_u16().ok_or_else(trunc)?;
        }
        EVectorVMOp::acquireindex => {
            let const_flag = reader.read_u8().ok_or_else(trunc)?;
            ins.data_set = reader.read_u16().ok_or_else(trunc)?;
            let keep_val = reader.read_u16().ok_or_else(trunc)?;
            let keep = if (const_flag & 1) != 0 {
                make_const_operand(keep_val)?
            } else {
                FRefOperand {
                    index: keep_val,
                    ..FRefOperand::default()
                }
            };
            ins.inputs.push(keep);
            ins.outputs.push(reader.read_u16().ok_or_else(trunc)?);
        }
        EVectorVMOp::exec_index => {
            ins.outputs.push(reader.read_u16().ok_or_else(trunc)?);
        }
        EVectorVMOp::update_id | EVectorVMOp::acquire_id => {
            ins.data_set = reader.read_u16().ok_or_else(trunc)?;
            let index_reg = reader.read_u16().ok_or_else(trunc)?;
            let tag_reg = reader.read_u16().ok_or_else(trunc)?;
            if ins.op == EVectorVMOp::update_id {
                ins.inputs.push(FRefOperand {
                    index: index_reg,
                    ..FRefOperand::default()
                });
                ins.inputs.push(FRefOperand {
                    index: tag_reg,
                    ..FRefOperand::default()
                });
            } else {
                ins.outputs.push(index_reg);
                ins.outputs.push(tag_reg);
            }
        }
        EVectorVMOp::enter_stat_scope => {
            ins.aux = reader.read_u16().ok_or_else(trunc)?;
        }
        EVectorVMOp::exit_stat_scope => {}
        EVectorVMOp::external_func_call => {
            ins.aux = reader.read_u16().ok_or_else(trunc)?;
            let Some(func) = program.external_functions.get(ins.aux as usize) else {
                return Err(format!("external function {} is not bound", ins.aux));
            };
            for _ in 0..func.num_inputs {
                let value = reader.read_u16().ok_or_else(trunc)?;
                if value == 0xFFFF {
                    ins.inputs.push(FRefOperand {
                        is_valid: false,
                        ..FRefOperand::default()
                    });
                } else if (value & 0x8000) != 0 {
                    ins.inputs.push(FRefOperand {
                        index: value & 0x7FFF,
                        ..FRefOperand::default()
                    });
                } else {
                    ins.inputs.push(make_const_operand(value)?);
                }
            }
            for _ in 0..func.num_outputs {
                ins.outputs.push(reader.read_u16().ok_or_else(trunc)?);
            }
        }
        _ => {
            return Err(format!(
                "op {} at {ins_offset} is not supported by the reference",
                get_op_name(ins.op)
            ));
        }
    }
    let taken = FRefInstruction {
        op: ins.op,
        data_set: ins.data_set,
        aux: ins.aux,
        inputs: std::mem::take(&mut ins.inputs),
        outputs: std::mem::take(&mut ins.outputs),
    };
    Ok((taken, saw_done))
}

/// Decode all instructions in a compiler-format bytecode buffer.
fn decode_program(program: &FTestProgram) -> Result<Vec<FRefInstruction>, String> {
    let mut reader = ByteReader::new(&program.bytecode);
    let mut instructions = Vec::new();
    let mut saw_done = false;
    while reader.offset < reader.bytes.len() && !saw_done {
        let (ins, is_done) = decode_instruction(&mut reader, program)?;
        saw_done = is_done;
        instructions.push(ins);
    }
    if !saw_done {
        return Err("program does not end in done".to_string());
    }
    Ok(instructions)
}

/// Bitwise select between `a` (when mask bit is 1) and `b` (when 0).
fn select_bits(mask: u32, a: u32, b: u32) -> u32 {
    (mask & a) | (!mask & b)
}

/// Convert boolean flag into all-ones or all-zeros VM lane mask.
fn bool_bits(value: bool) -> u32 {
    if value { TRUE_MASK } else { 0 }
}

/// Truncate float to signed 32-bit int with UE 6 out-of-range sentinel.
fn float_to_int_truncate(value: f32) -> u32 {
    if !(value > -2_147_483_648.0 && value < 2_147_483_648.0) {
        return 0x8000_0000;
    }
    (value as i32) as u32
}

/// Divide signed ints while avoiding zero-divisor and MIN/-1 traps.
fn safe_int_divide(numerator: i32, denominator: i32) -> i32 {
    if denominator == 0 {
        return 0;
    }
    if denominator == -1 && numerator == i32::MIN {
        return i32::MAX;
    }
    numerator / denominator
}

/// Scalar arccosine approximation matching VectorVM reference semantics.
fn ref_acos(a: f32) -> f32 {
    let s = (1.0 - a) * (1.0 + a);
    let sqrt_s = if s > DIV_EPSILON { s.sqrt() } else { 0.0 };
    sqrt_s.atan2(a)
}

/// Return maximum following UE `FMath::Max` NaN tie behavior.
fn fmath_max(a: f32, b: f32) -> f32 {
    if a >= b { a } else { b }
}

/// Return minimum following UE `FMath::Min` NaN tie behavior.
fn fmath_min(a: f32, b: f32) -> f32 {
    if a <= b { a } else { b }
}

/// Scalar reference interpreter for compiler-format VectorVM bytecode.
pub struct FReferenceInterpreter;

impl FReferenceInterpreter {
    /// Evaluate one scalar ALU opcode using UE 6 reference semantics.
    pub fn eval_op(op: EVectorVMOp, inputs: &[u32; 3]) -> Option<u32> {
        let a = f32::from_bits(inputs[0]);
        let b = f32::from_bits(inputs[1]);
        let c = f32::from_bits(inputs[2]);
        let ia = inputs[0] as i32;
        let ib = inputs[1] as i32;
        let ic = inputs[2] as i32;
        let bits = match op {
            EVectorVMOp::add => (a + b).to_bits(),
            EVectorVMOp::sub => (a - b).to_bits(),
            EVectorVMOp::mul => (a * b).to_bits(),
            EVectorVMOp::div => (if b.abs() > DIV_EPSILON { a / b } else { 0.0 }).to_bits(),
            EVectorVMOp::mad => (a * b + c).to_bits(),
            EVectorVMOp::lerp => (a + c * (b - a)).to_bits(),
            EVectorVMOp::rcp => (if a.abs() > DIV_EPSILON { 1.0 / a } else { 0.0 }).to_bits(),
            EVectorVMOp::rsq => (if a > DIV_EPSILON { 1.0 / a.sqrt() } else { 0.0 }).to_bits(),
            EVectorVMOp::sqrt => (if a > DIV_EPSILON { a.sqrt() } else { 0.0 }).to_bits(),
            EVectorVMOp::neg => (0.0f32 - a).to_bits(),
            EVectorVMOp::abs => inputs[0] & 0x7FFF_FFFF,
            EVectorVMOp::exp => a.exp().to_bits(),
            EVectorVMOp::exp2 => a.exp2().to_bits(),
            EVectorVMOp::log => (if a > 0.0 { a.ln() } else { 0.0 }).to_bits(),
            EVectorVMOp::log2 => a.log2().to_bits(),
            EVectorVMOp::sin => a.sin().to_bits(),
            EVectorVMOp::cos => a.cos().to_bits(),
            EVectorVMOp::tan => a.tan().to_bits(),
            EVectorVMOp::asin => a.clamp(-1.0, 1.0).asin().to_bits(),
            EVectorVMOp::acos => ref_acos(a).to_bits(),
            EVectorVMOp::atan => a.atan().to_bits(),
            EVectorVMOp::atan2 => a.atan2(b).to_bits(),
            EVectorVMOp::ceil => a.ceil().to_bits(),
            EVectorVMOp::floor => a.floor().to_bits(),
            EVectorVMOp::fmod => (a % b).to_bits(),
            EVectorVMOp::frac => (a - a.floor()).to_bits(),
            EVectorVMOp::trunc => a.trunc().to_bits(),
            EVectorVMOp::clamp => fmath_min(fmath_max(a, b), c).to_bits(),
            EVectorVMOp::min => fmath_min(a, b).to_bits(),
            EVectorVMOp::max => fmath_max(a, b).to_bits(),
            EVectorVMOp::pow => (if a > DIV_EPSILON { a.powf(b) } else { 0.0 }).to_bits(),
            EVectorVMOp::round => a.round_ties_even().to_bits(),
            EVectorVMOp::sign => (if a == 0.0 {
                0.0f32
            } else if a > 0.0 {
                1.0f32
            } else {
                -1.0f32
            })
            .to_bits(),
            EVectorVMOp::step => (if b - a >= 0.0 { 1.0f32 } else { 0.0f32 }).to_bits(),
            EVectorVMOp::noise | EVectorVMOp::noise2D | EVectorVMOp::noise3D => 0.0f32.to_bits(),
            EVectorVMOp::cmplt => bool_bits(a < b),
            EVectorVMOp::cmple => bool_bits(a <= b),
            EVectorVMOp::cmpgt => bool_bits(a > b),
            EVectorVMOp::cmpge => bool_bits(a >= b),
            EVectorVMOp::cmpeq => bool_bits(a == b),
            EVectorVMOp::cmpneq => bool_bits(a != b),
            EVectorVMOp::select => select_bits(inputs[0], inputs[1], inputs[2]),
            EVectorVMOp::addi => inputs[0].wrapping_add(inputs[1]),
            EVectorVMOp::subi => inputs[0].wrapping_sub(inputs[1]),
            EVectorVMOp::muli => inputs[0].wrapping_mul(inputs[1]),
            EVectorVMOp::divi => safe_int_divide(ia, ib) as u32,
            EVectorVMOp::clampi => ia.max(ib).min(ic) as u32,
            EVectorVMOp::mini => ia.min(ib) as u32,
            EVectorVMOp::maxi => ia.max(ib) as u32,
            EVectorVMOp::absi => {
                if ia < 0 {
                    0u32.wrapping_sub(inputs[0])
                } else {
                    inputs[0]
                }
            }
            EVectorVMOp::negi => 0u32.wrapping_sub(inputs[0]),
            EVectorVMOp::signi => {
                if ia == 0 {
                    0
                } else if ia > 0 {
                    1
                } else {
                    0xFFFF_FFFF
                }
            }
            EVectorVMOp::cmplti => bool_bits(ia < ib),
            EVectorVMOp::cmplei => bool_bits(ia <= ib),
            EVectorVMOp::cmpgti => bool_bits(ia > ib),
            EVectorVMOp::cmpgei => bool_bits(ia >= ib),
            EVectorVMOp::cmpeqi => bool_bits(ia == ib),
            EVectorVMOp::cmpneqi => bool_bits(ia != ib),
            EVectorVMOp::bit_and | EVectorVMOp::logic_and => inputs[0] & inputs[1],
            EVectorVMOp::bit_or | EVectorVMOp::logic_or => inputs[0] | inputs[1],
            EVectorVMOp::bit_xor | EVectorVMOp::logic_xor => inputs[0] ^ inputs[1],
            EVectorVMOp::bit_not | EVectorVMOp::logic_not => !inputs[0],
            EVectorVMOp::bit_lshift => inputs[0].wrapping_shl(inputs[1] & 31),
            EVectorVMOp::bit_rshift => (ia >> (inputs[1] & 31)) as u32,
            EVectorVMOp::f2i => float_to_int_truncate(a),
            EVectorVMOp::i2f => (ia as f32).to_bits(),
            EVectorVMOp::f2b => bool_bits(a != 0.0),
            EVectorVMOp::b2f => select_bits(inputs[0], 1.0f32.to_bits(), 0),
            EVectorVMOp::i2b => bool_bits(ia != 0),
            EVectorVMOp::b2i => select_bits(inputs[0], 1, 0),
            EVectorVMOp::fasi | EVectorVMOp::iasf => inputs[0],
            _ => return None,
        };
        Some(bits)
    }

    /// Execute a test case sequentially instance-by-instance as the oracle reference.
    pub fn run(test_case: &FTestCase, num_instances: usize) -> Result<FTestOutput, String> {
        let instructions = decode_program(&test_case.program)?;
        let num_registers = compute_num_registers(&instructions, &test_case.program.constants)?;
        let num_data_sets = test_case.outputs.len();
        let mut out_result = init_reference_output(test_case, num_instances, num_data_sets);
        let spawn_base: Vec<usize> = out_result
            .ids
            .iter()
            .map(|id_tbl| {
                let used = (id_tbl.num_spawned_ids.max(0) as usize) + num_instances;
                id_tbl.free_id_table.len().saturating_sub(used)
            })
            .collect();
        let mut num_spawned_this_run = vec![0usize; out_result.ids.len()];
        let mut registers = vec![0u32; num_registers];
        let mut acquired_index = vec![-1i32; num_data_sets];

        for instance in 0..num_instances {
            registers.fill(0);
            acquired_index.fill(-1);
            for ins in &instructions {
                exec_reference_instruction(
                    ins,
                    test_case,
                    instance,
                    &spawn_base,
                    &mut num_spawned_this_run,
                    &mut registers,
                    &mut acquired_index,
                    &mut out_result,
                )?;
            }
        }
        Ok(out_result)
    }
}

/// Compute register file size required by reference decoding and validate constant indices.
fn compute_num_registers(
    instructions: &[FRefInstruction],
    constants: &[u32],
) -> Result<usize, String> {
    let mut num_registers = 1usize;
    for ins in instructions {
        for op in &ins.inputs {
            if !op.is_constant && op.is_valid {
                num_registers = num_registers.max(op.index as usize + 1);
            } else if op.is_constant && (op.index as usize) >= constants.len() {
                return Err(format!(
                    "constant {} is outside the constant table",
                    op.index
                ));
            }
        }
        for &out in &ins.outputs {
            if out != 0xFFFF {
                num_registers = num_registers.max(out as usize + 1);
            }
        }
    }
    Ok(num_registers)
}

/// Allocate zero-initialized reference output columns and clone initial ID tables.
fn init_reference_output(
    test_case: &FTestCase,
    num_instances: usize,
    num_data_sets: usize,
) -> FTestOutput {
    let mut data_sets = Vec::with_capacity(num_data_sets);
    for layout in &test_case.outputs {
        data_sets.push(FDataSetBuffers {
            floats: vec![vec![0u32; num_instances]; layout.num_floats],
            ints: vec![vec![0u32; num_instances]; layout.num_ints],
            halfs: vec![vec![0u16; num_instances]; layout.num_halfs],
        });
    }
    FTestOutput {
        data_sets,
        num_output_instances: vec![0; num_data_sets],
        num_instances,
        ids: test_case.ids.clone(),
    }
}

/// Read an operand value from constant table or register file.
fn read_ref_operand(op: FRefOperand, constants: &[u32], registers: &[u32]) -> u32 {
    if !op.is_valid {
        0
    } else if op.is_constant {
        constants[op.index as usize]
    } else {
        registers[op.index as usize]
    }
}

/// Execute input read instruction for one reference instance.
fn exec_ref_input(
    ins: &FRefInstruction,
    test_case: &FTestCase,
    instance: usize,
    registers: &mut [u32],
) -> Result<(), String> {
    let ds_idx = ins.data_set as usize;
    let ds = test_case
        .inputs
        .get(ds_idx)
        .ok_or_else(|| format!("input data set {ds_idx} is missing"))?;
    let no_advance = ins.op as u8 >= EVectorVMOp::inputdata_noadvance_float as u8;
    let element = if no_advance { 0 } else { instance };
    let ty = ((ins.op as i32) - (EVectorVMOp::inputdata_float as i32)) % 3;
    let col_idx = ins.aux as usize;
    let value = match ty {
        0 => ds.floats.get(col_idx).and_then(|c| c.get(element)).copied(),
        1 => ds.ints.get(col_idx).and_then(|c| c.get(element)).copied(),
        2 => ds
            .halfs
            .get(col_idx)
            .and_then(|c| c.get(element))
            .map(|&h| half_to_float(h).to_bits()),
        _ => None,
    }
    .ok_or_else(|| {
        format!(
            "{} reads missing column {}/{}",
            get_op_name(ins.op),
            ins.data_set,
            ins.aux
        )
    })?;
    registers[ins.outputs[0] as usize] = value;
    Ok(())
}

/// Execute `update_id` instruction for one reference instance.
fn exec_ref_update_id(
    ins: &FRefInstruction,
    constants: &[u32],
    registers: &[u32],
    acquired_index: &[i32],
    out_result: &mut FTestOutput,
) -> Result<(), String> {
    let ds_idx = ins.data_set as usize;
    let ids = out_result
        .ids
        .get_mut(ds_idx)
        .filter(|t| t.enabled)
        .ok_or_else(|| format!("data set {} has no ID tables", ins.data_set))?;
    let id = read_ref_operand(ins.inputs[0], constants, registers) as i32;
    let index = acquired_index.get(ds_idx).copied().unwrap_or(-1);
    if index != -1 {
        if id < 0 || (id as usize) >= ids.id_table.len() {
            return Err(format!("update_id: ID {id} is outside the ID table"));
        }
        ids.id_table[id as usize] = index;
        ids.max_used_id = ids.max_used_id.max(id);
    } else {
        if ids.num_free_ids < 0 || (ids.num_free_ids as usize) >= ids.free_id_table.len() {
            return Err("update_id: free ID table overflow".to_string());
        }
        let slot = ids.num_free_ids as usize;
        ids.free_id_table[slot] = id;
        ids.num_free_ids += 1;
    }
    Ok(())
}

/// Execute `acquire_id` instruction for one reference instance.
fn exec_ref_acquire_id(
    ins: &FRefInstruction,
    spawn_base: &[usize],
    num_spawned_this_run: &mut [usize],
    registers: &mut [u32],
    out_result: &mut FTestOutput,
) -> Result<(), String> {
    let ds_idx = ins.data_set as usize;
    let ids = out_result
        .ids
        .get_mut(ds_idx)
        .filter(|t| t.enabled)
        .ok_or_else(|| format!("data set {} has no ID tables", ins.data_set))?;
    if ids.num_free_ids <= 0 {
        return Err("acquire_id: no free IDs".to_string());
    }
    ids.num_free_ids -= 1;
    let id = ids.free_id_table[ids.num_free_ids as usize];
    let spawn_slot = spawn_base[ds_idx] + num_spawned_this_run[ds_idx];
    num_spawned_this_run[ds_idx] += 1;
    if spawn_slot >= ids.free_id_table.len() {
        return Err("acquire_id: spawned ID region overflows the free ID table".to_string());
    }
    ids.free_id_table[spawn_slot] = id;
    ids.num_spawned_ids += 1;
    registers[ins.outputs[0] as usize] = id as u32;
    registers[ins.outputs[1] as usize] = ids.id_acquire_tag as u32;
    Ok(())
}

/// Execute an `outputdata_*` instruction for one reference instance.
fn exec_ref_output(
    ins: &FRefInstruction,
    constants: &[u32],
    registers: &[u32],
    out_result: &mut FTestOutput,
) -> Result<(), String> {
    let index = read_ref_operand(ins.inputs[0], constants, registers) as i32;
    let value = read_ref_operand(ins.inputs[1], constants, registers);
    if index < 0 {
        return Ok(());
    }
    let ds_idx = ins.data_set as usize;
    let out = out_result
        .data_sets
        .get_mut(ds_idx)
        .ok_or_else(|| format!("output data set {} has no layout", ins.data_set))?;
    let col = ins.aux as usize;
    let idx = index as usize;
    let written = match ins.op {
        EVectorVMOp::outputdata_float => out
            .floats
            .get_mut(col)
            .and_then(|c| c.get_mut(idx))
            .map(|s| *s = value)
            .is_some(),
        EVectorVMOp::outputdata_int32 => out
            .ints
            .get_mut(col)
            .and_then(|c| c.get_mut(idx))
            .map(|s| *s = value)
            .is_some(),
        EVectorVMOp::outputdata_half => out
            .halfs
            .get_mut(col)
            .and_then(|c| c.get_mut(idx))
            .map(|s| *s = float_to_half_rtne(f32::from_bits(value)))
            .is_some(),
        _ => false,
    };
    if !written {
        return Err(format!(
            "{} writes missing column {}/{}",
            get_op_name(ins.op),
            ins.data_set,
            ins.aux
        ));
    }
    Ok(())
}

/// Execute one decoded instruction in the scalar reference interpreter.
#[allow(clippy::too_many_arguments)]
fn exec_reference_instruction(
    ins: &FRefInstruction,
    test_case: &FTestCase,
    instance: usize,
    spawn_base: &[usize],
    num_spawned_this_run: &mut [usize],
    registers: &mut [u32],
    acquired_index: &mut [i32],
    out_result: &mut FTestOutput,
) -> Result<(), String> {
    let constants = &test_case.program.constants;
    match ins.op {
        EVectorVMOp::done | EVectorVMOp::enter_stat_scope | EVectorVMOp::exit_stat_scope => {}
        EVectorVMOp::inputdata_float
        | EVectorVMOp::inputdata_int32
        | EVectorVMOp::inputdata_half
        | EVectorVMOp::inputdata_noadvance_float
        | EVectorVMOp::inputdata_noadvance_int32
        | EVectorVMOp::inputdata_noadvance_half => {
            exec_ref_input(ins, test_case, instance, registers)?;
        }
        EVectorVMOp::acquireindex => {
            let keep = (read_ref_operand(ins.inputs[0], constants, registers) & 0x8000_0000) != 0;
            let ds_idx = ins.data_set as usize;
            let mut index = 0xFFFF_FFFFu32;
            if keep && ds_idx < out_result.num_output_instances.len() {
                index = out_result.num_output_instances[ds_idx] as u32;
                out_result.num_output_instances[ds_idx] += 1;
            }
            if ds_idx < acquired_index.len() {
                acquired_index[ds_idx] = index as i32;
            }
            registers[ins.outputs[0] as usize] = index;
        }
        EVectorVMOp::update_id => {
            exec_ref_update_id(ins, constants, registers, acquired_index, out_result)?;
        }
        EVectorVMOp::acquire_id => {
            exec_ref_acquire_id(ins, spawn_base, num_spawned_this_run, registers, out_result)?;
        }
        EVectorVMOp::outputdata_float
        | EVectorVMOp::outputdata_int32
        | EVectorVMOp::outputdata_half => {
            exec_ref_output(ins, constants, registers, out_result)?;
        }
        EVectorVMOp::exec_index => {
            registers[ins.outputs[0] as usize] = instance as u32;
        }
        EVectorVMOp::external_func_call => {
            let func = &test_case.program.external_functions[ins.aux as usize];
            let fn_inputs: Vec<u32> = ins
                .inputs
                .iter()
                .map(|&op| read_ref_operand(op, constants, registers))
                .collect();
            let mut fn_outputs = vec![0u32; func.num_outputs.max(0) as usize];
            (func.function)(&fn_inputs, &mut fn_outputs);
            for (output_idx, &out_reg) in ins.outputs.iter().enumerate() {
                if out_reg != 0xFFFF {
                    registers[out_reg as usize] = fn_outputs[output_idx];
                }
            }
        }
        _ => {
            let mut vals = [0u32; 3];
            for (idx, &op) in ins.inputs.iter().take(3).enumerate() {
                vals[idx] = read_ref_operand(op, constants, registers);
            }
            let out_val = FReferenceInterpreter::eval_op(ins.op, &vals).ok_or_else(|| {
                format!(
                    "{} has no scalar semantics in the reference",
                    get_op_name(ins.op)
                )
            })?;
            registers[ins.outputs[0] as usize] = out_val;
        }
    }
    Ok(())
}
