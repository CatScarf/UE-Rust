use std::sync::atomic::{AtomicBool, Ordering};

static CVAR_RIG_VM_ENABLE_VARIANTS: AtomicBool = AtomicBool::new(true);

/// Return whether RigVM variants are enabled.
pub fn are_variants_enabled() -> bool {
    CVAR_RIG_VM_ENABLE_VARIANTS.load(Ordering::Relaxed)
}

/// Update the RigVM.EnableVariants toggle and return the previous value.
pub fn set_variants_enabled(enabled: bool) -> bool {
    CVAR_RIG_VM_ENABLE_VARIANTS.swap(enabled, Ordering::Relaxed)
}

/// Combine two 32-bit hashes using UE 6 HashCombine mixing.
pub const fn hash_combine_u32(a: u32, c: u32) -> u32 {
    let mut b = 0x9e37_79b9u32;
    let mut x = a.wrapping_add(b);
    let mut y = c;
    x = x.wrapping_sub(y);
    x = x.wrapping_sub(b);
    x ^= b >> 13;
    y = y.wrapping_sub(b);
    y = y.wrapping_sub(x);
    y ^= x << 8;
    b = b.wrapping_sub(x);
    b = b.wrapping_sub(y);
    b ^= y >> 13;
    x = x.wrapping_sub(y);
    x = x.wrapping_sub(b);
    x ^= b >> 12;
    y = y.wrapping_sub(b);
    y = y.wrapping_sub(x);
    y ^= x << 16;
    b = b.wrapping_sub(x);
    b = b.wrapping_sub(y);
    b ^= y >> 5;
    x = x.wrapping_sub(y);
    x = x.wrapping_sub(b);
    x ^= b >> 3;
    y = y.wrapping_sub(b);
    y = y.wrapping_sub(x);
    y ^= x << 10;
    b = b.wrapping_sub(x);
    b = b.wrapping_sub(y);
    b ^= y >> 15;
    b
}

/// Hash a UTF-8 string deterministically into a 32-bit value.
pub fn hash_str_u32(text: &str) -> u32 {
    let mut h = 2_166_136_261u32;
    for byte in text.as_bytes() {
        h ^= u32::from(*byte);
        h = h.wrapping_mul(16_777_619);
    }
    h
}

/// 128-bit GUID matching UE 6 FGuid layout.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FRigVMGuid {
    pub a: u32,
    pub b: u32,
    pub c: u32,
    pub d: u32,
}

impl FRigVMGuid {
    /// Construct a GUID from four 32-bit words.
    pub const fn new(a: u32, b: u32, c: u32, d: u32) -> Self {
        Self { a, b, c, d }
    }

    /// Return true when at least one word of the GUID is non-zero.
    pub const fn is_valid(&self) -> bool {
        (self.a | self.b | self.c | self.d) != 0
    }

    /// Clear all four words to invalidate the GUID.
    pub fn invalidate(&mut self) {
        *self = Self::default();
    }

    /// Produce a deterministic GUID from an asset or object path string.
    pub fn new_deterministic(path: &str) -> Self {
        let h0 = hash_str_u32(path);
        let h1 = hash_combine_u32(h0, 0x517c_c1b7);
        let h2 = hash_combine_u32(h1, path.len() as u32);
        let h3 = hash_combine_u32(h2, h0 ^ 0xa5a5_5a5a);
        Self::new(h0 | 1, h1, h2, h3)
    }

    /// Format the GUID as 32 uppercase hexadecimal characters matching UE FGuid::ToString.
    pub fn to_digits(&self) -> String {
        format!("{:08X}{:08X}{:08X}{:08X}", self.a, self.b, self.c, self.d)
    }

    /// Hash the GUID into a 32-bit integer.
    pub const fn type_hash(&self) -> u32 {
        hash_combine_u32(
            hash_combine_u32(self.a, self.b),
            hash_combine_u32(self.c, self.d),
        )
    }
}

/// Linear RGBA color matching UE 6 FLinearColor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMLinearColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Default for FRigVMLinearColor {
    /// Default to opaque white matching FLinearColor::White.
    fn default() -> Self {
        Self::WHITE
    }
}

impl FRigVMLinearColor {
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };

    /// Construct a linear RGBA color.
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Hash the four IEEE-754 channel words.
    pub fn type_hash(&self) -> u32 {
        let h0 = hash_combine_u32(self.r.to_bits(), self.g.to_bits());
        let h1 = hash_combine_u32(self.b.to_bits(), self.a.to_bits());
        hash_combine_u32(h0, h1)
    }
}

/// User-applied variant tag matching UE 6 FRigVMTag.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMTag {
    pub name: String,
    pub label: String,
    pub tool_tip: String,
    pub color: FRigVMLinearColor,
    pub show_in_user_interface: bool,
    pub marks_subject_as_invalid: bool,
}

impl Default for FRigVMTag {
    /// Construct an empty default tag with white color and UI visibility enabled.
    fn default() -> Self {
        Self {
            name: String::new(),
            label: String::new(),
            tool_tip: String::new(),
            color: FRigVMLinearColor::WHITE,
            show_in_user_interface: true,
            marks_subject_as_invalid: false,
        }
    }
}

impl FRigVMTag {
    /// Construct a tag with explicit fields.
    pub fn new(
        name: impl Into<String>,
        label: impl Into<String>,
        tool_tip: impl Into<String>,
        color: FRigVMLinearColor,
        show_in_user_interface: bool,
        marks_subject_as_invalid: bool,
    ) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            tool_tip: tool_tip.into(),
            color,
            show_in_user_interface,
            marks_subject_as_invalid,
        }
    }

    /// Return true when the tag carries a non-empty name.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty() && !self.name.eq_ignore_ascii_case("None")
    }

    /// Return the display label, falling back to the tag name when blank.
    pub fn get_label(&self) -> &str {
        if self.label.is_empty() {
            &self.name
        } else {
            &self.label
        }
    }

    /// Compute the UE 6 FRigVMTag hash over all fields.
    pub fn type_hash(&self) -> u32 {
        let mut h = hash_str_u32(&self.name);
        h = hash_combine_u32(h, hash_str_u32(&self.label));
        h = hash_combine_u32(h, hash_str_u32(&self.tool_tip));
        h = hash_combine_u32(h, self.color.type_hash());
        h = hash_combine_u32(h, u32::from(self.show_in_user_interface));
        hash_combine_u32(h, u32::from(self.marks_subject_as_invalid))
    }
}

/// Variant descriptor matching UE 6 FRigVMVariant.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FRigVMVariant {
    pub guid: FRigVMGuid,
    pub tags: Vec<FRigVMTag>,
}

impl FRigVMVariant {
    /// Return true when this variant owns a valid non-zero GUID.
    pub fn is_valid(&self) -> bool {
        self.guid.is_valid()
    }

    /// Generate a deterministic GUID for a non-empty path or a unique seed otherwise.
    pub fn generate_guid(path: &str) -> FRigVMGuid {
        if !path.is_empty() {
            FRigVMGuid::new_deterministic(path)
        } else {
            FRigVMGuid::new_deterministic("RigVMVariant::Generated")
        }
    }
}

/// Non-serialized reference pairing an object path with a RigVM variant.
#[derive(Debug, Default, Clone)]
pub struct FRigVMVariantRef {
    pub object_path: String,
    pub variant: FRigVMVariant,
}

impl FRigVMVariantRef {
    /// Construct a variant reference from an object path and variant descriptor.
    pub fn new(object_path: impl Into<String>, variant: FRigVMVariant) -> Self {
        Self {
            object_path: object_path.into(),
            variant,
        }
    }

    /// Return true when both object path and variant GUID are valid.
    pub fn is_valid(&self) -> bool {
        !self.object_path.is_empty() && self.variant.is_valid()
    }

    /// Compute the UE 6 FRigVMVariantRef hash over path and variant GUID.
    pub fn type_hash(&self) -> u32 {
        hash_combine_u32(
            hash_str_u32(&self.object_path),
            self.variant.guid.type_hash(),
        )
    }
}

impl PartialEq for FRigVMVariantRef {
    /// Compare variant references by GUID and object path matching UE 6 operator==.
    fn eq(&self, other: &Self) -> bool {
        self.variant.guid == other.variant.guid && self.object_path == other.object_path
    }
}
