/// Unique deterministic identifier for a spline curve family and value type matching UE 6 FSplineTypeId.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FSplineTypeId(pub u32);

impl FSplineTypeId {
    /// Compute a stable 32-bit FNV-1a type identifier from `family_name` and `value_type_name`.
    pub fn from_names(family_name: &str, value_type_name: &str) -> Self {
        let mut h: u32 = 2_166_136_261;
        for b in family_name
            .as_bytes()
            .iter()
            .chain(b"::")
            .chain(value_type_name.as_bytes())
        {
            h ^= u32::from(*b);
            h = h.wrapping_mul(16_777_619);
        }
        Self(h)
    }

    /// Return true when a non-zero spline type identifier is assigned.
    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }
}
