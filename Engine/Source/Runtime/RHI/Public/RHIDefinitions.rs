/// Select which winding is discarded after projecting a triangle.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum ERasterizerCullMode {
    None,
    Clockwise,
    CounterClockwise,
}

impl ERasterizerCullMode {
    pub const ALL: [Self; 3] = [Self::None, Self::Clockwise, Self::CounterClockwise];

    /// Reverse a projected winding without enabling culling for two-sided surfaces.
    pub fn inverse(self) -> Self {
        match self {
            Self::None => Self::None,
            Self::Clockwise => Self::CounterClockwise,
            Self::CounterClockwise => Self::Clockwise,
        }
    }

    /// Apply the material flag before interpreting the primitive's reverse-culling flag.
    pub fn for_mesh(two_sided: bool, reverse: bool) -> Self {
        if two_sided {
            Self::None
        } else if reverse {
            Self::CounterClockwise
        } else {
            Self::Clockwise
        }
    }
}
