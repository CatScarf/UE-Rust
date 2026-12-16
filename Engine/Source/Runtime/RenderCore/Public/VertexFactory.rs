/// Section policy packed in the fourth component of the final geometry row.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(transparent)]
pub struct FRayTracingGeometrySegmentFlags(u32);

impl FRayTracingGeometrySegmentFlags {
    const HIDDEN: u32 = 1;
    const DISABLE_SHADOW: u32 = 2;
    const FORCE_OPAQUE: u32 = 4;

    /// Encode only overrides so legacy geometry retains its normal behavior.
    pub fn new(visible: bool, casts_shadow: bool, force_opaque: bool) -> Self {
        Self(
            (u32::from(!visible) * Self::HIDDEN)
                | (u32::from(!casts_shadow) * Self::DISABLE_SHADOW)
                | (u32::from(force_opaque) * Self::FORCE_OPAQUE),
        )
    }

    /// Preserve the section bits in the packed vertex stream.
    pub fn bits(self) -> u32 {
        self.0
    }

    /// Reject unsupported bits before submitting hardware geometry.
    pub fn from_bits(bits: u32) -> Result<Self, String> {
        if bits & !(Self::HIDDEN | Self::DISABLE_SHADOW | Self::FORCE_OPAQUE) != 0 {
            return Err(format!("Invalid ray tracing section flags {bits:#x}"));
        }
        Ok(Self(bits))
    }

    /// Retain camera and indirect visibility when only shadow casting is disabled.
    pub fn visibility(self, mask: u32) -> u32 {
        if self.0 & Self::HIDDEN != 0 {
            0
        } else if self.0 & Self::DISABLE_SHADOW != 0 {
            mask & !1
        } else {
            mask
        }
    }

    /// Bypass masked material rejection for explicitly opaque sections.
    pub fn force_opaque(self) -> bool {
        self.0 & Self::FORCE_OPAQUE != 0
    }
}

pub struct FVertexFactory {
    pub positions: [[f32; 2]; 3],
}

impl FVertexFactory {
    /// Cover the viewport with one clip-space triangle without a diagonal seam.
    pub fn fullscreen() -> Self {
        Self {
            positions: [[-1., -1.], [3., -1.], [-1., 3.]],
        }
    }

    /// Encode the position stream as root constants for the vertex stage.
    pub fn constants(&self) -> [u32; 6] {
        std::array::from_fn(|i| self.positions[i / 2][i % 2].to_bits())
    }
}
