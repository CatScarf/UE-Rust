/// Binary16 storage shared by the static mesh vertex formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FFloat16(pub u16);

impl FFloat16 {
    /// Round one positive significand at the requested binary point, resolving ties to even.
    fn rounded(n: u32, shift: u32) -> u32 {
        let keep = n >> shift;
        let tail = n & ((1 << shift) - 1);
        let mid = 1 << (shift - 1);
        keep + u32::from(tail > mid || (tail == mid && keep & 1 != 0))
    }

    /// Encode an IEEE value with round-to-nearest-even except for legacy mesh UV storage.
    pub fn encode(value: f32, truncate: bool) -> Self {
        let source = value.to_bits();
        let sign = (source >> 16) as u16 & 0x8000;
        let exponent = (source >> 23) & 255;
        let fraction = source & 0x7fffff;
        let payload = match exponent {
            0..=101 => 0,
            102..=112 => {
                let shift = 126 - exponent;
                let significand = fraction | 0x800000;
                if truncate {
                    (significand + (1 << (shift - 1))) >> shift
                } else {
                    Self::rounded(significand, shift)
                }
            }
            113..=142 => {
                let mantissa = if truncate {
                    fraction >> 13
                } else {
                    Self::rounded(fraction, 13)
                };
                ((exponent - 112) << 10) + mantissa
            }
            _ if truncate => 0x7bff,
            255 if fraction != 0 => 0x7e00 | (fraction >> 13),
            _ => 0x7c00,
        };
        Self(sign | payload as u16)
    }

    /// Expand normal, subnormal and special vertex values into shader input precision.
    pub fn value(self) -> f32 {
        let bits = u32::from(self.0);
        let sign = (bits & 0x8000) << 16;
        let mantissa = bits & 1023;
        match (bits >> 10) & 31 {
            0 => f32::from_bits(sign | 0x33800000) * mantissa as f32,
            31 => f32::from_bits(sign | 0x7f800000 | (mantissa << 13)),
            e => f32::from_bits(sign | ((e + 112) << 23) | (mantissa << 13)),
        }
    }
}
