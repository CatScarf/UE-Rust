/// Unsigned R11G11B10 float texel with a shared five-bit exponent width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FFloat3Packed(pub u32);

impl FFloat3Packed {
    /// Truncate a nonnegative float to the finite precision of a typed UAV store.
    fn encode(value: f32, precision: u32) -> u32 {
        if value.is_nan() {
            return (31 << precision) | 1;
        }
        if value <= 0. {
            return 0;
        }
        if value.is_infinite() {
            return 31 << precision;
        }
        let bits = value.to_bits();
        let exponent = bits >> 23;
        if exponent < 113 {
            return (value * ((1u32 << (14 + precision)) as f32)) as u32;
        }
        if exponent >= 143 {
            return (31 << precision) - 1;
        }
        ((exponent - 112) << precision) | ((bits & 0x7fffff) >> (23 - precision))
    }

    /// Expand the exponent and handle denormalized values without a floating-point lookup table.
    fn decode(bits: u32, precision: u32) -> f32 {
        let exponent = (bits >> precision) & 31;
        let mantissa = bits & ((1 << precision) - 1);
        if exponent == 0 {
            return mantissa as f32 / (1u32 << (14 + precision)) as f32;
        }
        let biased = if exponent == 31 { 255 } else { exponent + 112 };
        f32::from_bits((biased << 23) | (mantissa << (23 - precision)))
    }

    /// Pack radiance in DXGI channel order.
    pub fn new([r, g, b]: [f32; 3]) -> Self {
        Self(Self::encode(r, 6) | (Self::encode(g, 6) << 11) | (Self::encode(b, 5) << 22))
    }

    /// Expand packed radiance for bilinear filtering or image comparison.
    pub fn rgb(self) -> [f32; 3] {
        [
            Self::decode(self.0, 6),
            Self::decode(self.0 >> 11, 6),
            Self::decode(self.0 >> 22, 5),
        ]
    }
}
