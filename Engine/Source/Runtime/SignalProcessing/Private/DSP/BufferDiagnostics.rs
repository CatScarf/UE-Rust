use std::ops::{BitAnd, BitOr, BitOrAssign};

/// Bitfield of audio buffer diagnostics checks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ECheckBufferFlags(u32);

impl ECheckBufferFlags {
    pub const NONE: Self = Self(0);
    pub const INFINITY: Self = Self(1 << 1);
    pub const NAN: Self = Self(1 << 2);
    pub const DENORMALIZED: Self = Self(1 << 3);
    pub const ALL: Self = Self(Self::INFINITY.0 | Self::NAN.0 | Self::DENORMALIZED.0);

    /// Return the raw bitfield value.
    pub fn bits(self) -> u32 {
        self.0
    }

    /// Return whether every bit in the requested flags is present.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Return whether no flag bits are set.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for ECheckBufferFlags {
    type Output = Self;

    /// Combine two diagnostic flag sets.
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitAnd for ECheckBufferFlags {
    type Output = Self;

    /// Intersect two diagnostic flag sets.
    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitOrAssign for ECheckBufferFlags {
    /// Add the flags from another diagnostic set.
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Selects how a failed checked-buffer validation is reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EBufferCheckBehavior {
    Nothing,
    Ensure,
    Log,
    Break,
}

/// Return whether a sample uses a non-zero denormalized representation.
pub fn is_denormalized(in_value: f32) -> bool {
    in_value.is_subnormal()
}

/// Return the index of the first denormalized sample.
pub fn find_denormalized(in_buffer: &[f32]) -> Option<usize> {
    in_buffer.iter().position(|value| is_denormalized(*value))
}

/// Return whether any sample is denormalized.
pub fn contains_denormalized(in_buffer: &[f32]) -> bool {
    find_denormalized(in_buffer).is_some()
}

/// Return whether a sample is positive or negative infinity.
pub fn is_infinity(in_value: f32) -> bool {
    in_value.is_infinite()
}

/// Return the index of the first infinite sample.
pub fn find_infinity(in_buffer: &[f32]) -> Option<usize> {
    in_buffer.iter().position(|value| is_infinity(*value))
}

/// Return whether any sample is infinite.
pub fn contains_infinity(in_buffer: &[f32]) -> bool {
    find_infinity(in_buffer).is_some()
}

/// Return the index of the first NaN sample.
pub fn find_nan(in_buffer: &[f32]) -> Option<usize> {
    in_buffer.iter().position(|value| value.is_nan())
}

/// Return whether any sample is NaN.
pub fn contains_nan(in_buffer: &[f32]) -> bool {
    find_nan(in_buffer).is_some()
}

/// Return a pipe-delimited string describing the requested flag bits.
pub fn to_delimited_string(in_enum: ECheckBufferFlags) -> String {
    let mut result = Vec::new();
    if in_enum.contains(ECheckBufferFlags::INFINITY) {
        result.push("Infinity");
    }
    if in_enum.contains(ECheckBufferFlags::NAN) {
        result.push("Nan");
    }
    if in_enum.contains(ECheckBufferFlags::DENORMALIZED) {
        result.push("Denormalized");
    }
    if result.is_empty() {
        return "None".to_string();
    }
    result.join("|")
}

/// Validate one buffer against the requested diagnostic flags.
pub fn check_buffer(
    in_buffer: &[f32],
    in_flags: ECheckBufferFlags,
    out_failed_flags: &mut ECheckBufferFlags,
) -> bool {
    *out_failed_flags = ECheckBufferFlags::NONE;
    if in_flags == ECheckBufferFlags::ALL {
        let index = in_buffer
            .iter()
            .position(|value| is_denormalized(*value) || !value.is_finite());
        *out_failed_flags = classify_failure(in_buffer, index);
        return index.is_none();
    }
    if in_flags == ECheckBufferFlags::INFINITY | ECheckBufferFlags::NAN {
        let index = in_buffer.iter().position(|value| !value.is_finite());
        *out_failed_flags = classify_failure(in_buffer, index);
        return index.is_none();
    }
    if in_flags.contains(ECheckBufferFlags::NAN) && contains_nan(in_buffer) {
        *out_failed_flags |= ECheckBufferFlags::NAN;
        return false;
    }
    if in_flags.contains(ECheckBufferFlags::DENORMALIZED) && contains_denormalized(in_buffer) {
        *out_failed_flags |= ECheckBufferFlags::DENORMALIZED;
        return false;
    }
    if in_flags.contains(ECheckBufferFlags::INFINITY) && contains_infinity(in_buffer) {
        *out_failed_flags |= ECheckBufferFlags::INFINITY;
        return false;
    }
    true
}

/// Classify all diagnostic failures present in one sample.
fn classify_failure(in_buffer: &[f32], in_index: Option<usize>) -> ECheckBufferFlags {
    let Some(index) = in_index else {
        return ECheckBufferFlags::NONE;
    };
    let Some(bad_value) = in_buffer.get(index).copied() else {
        return ECheckBufferFlags::NONE;
    };
    let mut fail_flags = ECheckBufferFlags::NONE;
    if is_denormalized(bad_value) {
        fail_flags |= ECheckBufferFlags::DENORMALIZED;
    }
    if bad_value.is_nan() {
        fail_flags |= ECheckBufferFlags::NAN;
    }
    if is_infinity(bad_value) {
        fail_flags |= ECheckBufferFlags::INFINITY;
    }
    fail_flags
}
