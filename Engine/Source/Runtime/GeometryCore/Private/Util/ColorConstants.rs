/// Linear RGBA color matching UE 6 GeometryCore LinearColors.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FLinearColorf {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl FLinearColorf {
    /// Construct a linear RGBA color.
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Convert an sRGB 8-bit `(r, g, b)` triple to a linear color.
    pub fn from_srgb_u8(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: srgb_to_linear(f32::from(r) / 255.0),
            g: srgb_to_linear(f32::from(g) / 255.0),
            b: srgb_to_linear(f32::from(b) / 255.0),
            a: 1.0,
        }
    }
}

/// Convert a single `[0, 1]` sRGB component to linear space.
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Named linear color constants matching UE 6 UE::Geometry::LinearColors.
pub struct LinearColors;

impl LinearColors {
    pub const WHITE: FLinearColorf = FLinearColorf::new(1.0, 1.0, 1.0, 1.0);
    pub const BLACK: FLinearColorf = FLinearColorf::new(0.0, 0.0, 0.0, 1.0);
    pub const RED: FLinearColorf = FLinearColorf::new(1.0, 0.0, 0.0, 1.0);
    pub const GREEN: FLinearColorf = FLinearColorf::new(0.0, 1.0, 0.0, 1.0);
    pub const BLUE: FLinearColorf = FLinearColorf::new(0.0, 0.0, 1.0, 1.0);
    pub const YELLOW: FLinearColorf = FLinearColorf::new(1.0, 1.0, 0.0, 1.0);
    pub const CYAN: FLinearColorf = FLinearColorf::new(0.0, 1.0, 1.0, 1.0);
    pub const MAGENTA: FLinearColorf = FLinearColorf::new(1.0, 0.0, 1.0, 1.0);
    pub const GRAY: FLinearColorf = FLinearColorf::new(0.5, 0.5, 0.5, 1.0);

    /// Return a deterministic palette color for integer `index` matching LinearColors::SelectColor.
    pub fn select_color(index: usize) -> FLinearColorf {
        const PALETTE: [FLinearColorf; 8] = [
            LinearColors::RED,
            LinearColors::GREEN,
            LinearColors::BLUE,
            LinearColors::YELLOW,
            LinearColors::CYAN,
            LinearColors::MAGENTA,
            FLinearColorf::new(1.0, 0.5, 0.0, 1.0),
            FLinearColorf::new(0.5, 0.0, 1.0, 1.0),
        ];
        PALETTE[index % PALETTE.len()]
    }
}
