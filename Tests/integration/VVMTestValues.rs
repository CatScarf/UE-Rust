/// Value domains for VectorVM op inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EValueKind {
    Float,
    Positive,
    Unit,
    NonZero,
    Exponent,
    Angle,
    Tangent,
    Int,
    Shift,
    Bool,
}

const FLOATS: [f32; 20] = [
    0.0, 1.0, -1.0, 0.5, -0.5, 2.5, -2.5, 1.5, 3.75, -7.25, 100.0, -1000.5, 1.0e-3, -1.0e-3,
    1.0e-9, 12345.678, 0.3, -0.7, 7.0, 64.0,
];
const POSITIVES: [f32; 12] = [
    1.0e-3, 0.25, 0.5, 1.0, 2.0, 3.5, 10.0, 100.0, 1234.5, 0.01, 7.0, 42.0,
];
const UNITS: [f32; 12] = [
    -1.0, -0.75, -0.5, -0.1, 0.0, 0.1, 0.5, 0.75, 1.0, 0.33, -0.99, 0.999,
];
const NON_ZEROS: [f32; 12] = [
    1.0, -1.0, 0.5, -0.5, 2.5, -2.5, 3.75, -7.25, 100.0, 0.3, -0.7, 7.0,
];
const EXPONENTS: [f32; 12] = [
    -10.0, -2.5, -1.0, -0.5, 0.0, 0.5, 1.0, 2.0, 3.3, 10.0, 20.0, -20.0,
];
#[allow(clippy::approx_constant)]
const ANGLES: [f32; 12] = [
    -6.0, -3.14, -1.5, -0.5, 0.0, 0.5, 1.0, 1.5707, 3.0, 6.0, 10.0, -10.0,
];
const TANGENTS: [f32; 10] = [-1.2, -0.7, -0.3, 0.0, 0.3, 0.7, 1.2, 0.1, -0.1, 1.0];
const INTS: [i32; 12] = [
    0,
    1,
    -1,
    7,
    -13,
    100000,
    i32::MIN,
    i32::MAX,
    255,
    42,
    -100000,
    3,
];
const SHIFTS: [i32; 10] = [0, 1, 2, 3, 5, 8, 13, 16, 24, 31];
const BOOLS: [u32; 7] = [0xFFFF_FFFF, 0, 0, 0xFFFF_FFFF, 0xFFFF_FFFF, 0, 0xFFFF_FFFF];
const STRIDES: [i32; 5] = [1, 3, 7, 5, 11];
const OFFSETS: [i32; 5] = [0, 0, 5, 2, 9];

/// Return a deterministic value for one operand and instance.
pub fn make_value(kind: EValueKind, operand: i32, instance: i32) -> u32 {
    match kind {
        EValueKind::Float => pick_float(&FLOATS, operand, instance).to_bits(),
        EValueKind::Positive => pick_float(&POSITIVES, operand, instance).to_bits(),
        EValueKind::Unit => pick_float(&UNITS, operand, instance).to_bits(),
        EValueKind::NonZero => pick_float(&NON_ZEROS, operand, instance).to_bits(),
        EValueKind::Exponent => pick_float(&EXPONENTS, operand, instance).to_bits(),
        EValueKind::Angle => pick_float(&ANGLES, operand, instance).to_bits(),
        EValueKind::Tangent => pick_float(&TANGENTS, operand, instance).to_bits(),
        EValueKind::Int => pick_int(&INTS, operand, instance) as u32,
        EValueKind::Shift => pick_int(&SHIFTS, operand, instance) as u32,
        EValueKind::Bool => {
            let index = pick_index(BOOLS.len(), operand, instance);
            BOOLS[index]
        }
    }
}

/// Return a deterministic column for a value domain.
pub fn make_column(kind: EValueKind, operand: i32, num_instances: i32) -> Vec<u32> {
    (0..num_instances.max(0))
        .map(|instance| make_value(kind, operand, instance))
        .collect()
}

/// Return whether a value domain holds integer bits.
pub fn is_int_kind(kind: EValueKind) -> bool {
    matches!(kind, EValueKind::Int | EValueKind::Shift | EValueKind::Bool)
}

/// Pick a deterministic index by walking a fixed stride per operand slot.
fn pick_index(set_length: usize, operand: i32, instance: i32) -> usize {
    let slot = operand.rem_euclid(STRIDES.len() as i32) as usize;
    let length = set_length as i64;
    let index = (instance as i64 * STRIDES[slot] as i64
        + OFFSETS[slot] as i64
        + (instance / set_length as i32) as i64)
        % length;
    index.rem_euclid(length) as usize
}

/// Pick from a float table.
fn pick_float(values: &[f32], operand: i32, instance: i32) -> f32 {
    values[pick_index(values.len(), operand, instance)]
}

/// Pick from an integer table.
fn pick_int(values: &[i32], operand: i32, instance: i32) -> i32 {
    values[pick_index(values.len(), operand, instance)]
}
