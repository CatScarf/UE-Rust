use crate::Color;

pub struct FStyleColors;

impl FStyleColors {
    /// Composite Slate's disabled draw opacity over an opaque sRGB surface.
    pub fn disabled(color: Color, background: Color) -> Color {
        Self::blend(color, background, 0.45)
    }

    /// Compose a widget's subdued foreground against its current row background.
    pub fn subdued(foreground: Color, background: Color) -> Color {
        Self::blend(foreground, background, 0.6)
    }

    /// Blend a translucent foreground over a known solid Slate panel.
    pub fn blend(color: Color, background: Color, opacity: f32) -> Color {
        let mut rgb = color.to_le_bytes();
        for (value, base) in rgb.iter_mut().zip(background.to_le_bytes()).take(3) {
            *value = (opacity * f32::from(*value) + (1. - opacity) * f32::from(base)).round() as u8;
        }
        Color::from_le_bytes(rgb)
    }

    pub const BACKGROUND: Color = 0x151515;
    pub const PANEL: Color = 0x242424;
    pub const HEADER: Color = 0x2f2f2f;
    pub const RECESSED: Color = 0x1a1a1a;
    pub const WINDOW_BORDER: Color = 0x0f0f0f;
    pub const INPUT_OUTLINE: Color = 0x383838;
    pub const INPUT: Color = 0x0f0f0f;
    pub const DROPDOWN: Color = 0x383838;
    pub const OUTLINE: Color = 0x4c4c4c;
    pub const ACCENT_FOLDER: Color = 0xb68f55;
    pub const SECONDARY: Color = 0x383838;
    pub const HOVER: Color = 0x575757;
    pub const HOVER2: Color = 0x808080;
    pub const FOREGROUND: Color = 0xc0c0c0;
    pub const FOREGROUND_HEADER: Color = 0xc8c8c8;
    pub const SUCCESS: Color = 0x1fe44b;
    pub const ERROR: Color = 0xff4040;
    pub const WARNING: Color = 0xffb800;
    pub const FOREGROUND_INVERTED: Color = Self::INPUT;
    pub const PRIMARY: Color = 0x0070e0;
    pub const SELECT: Color = Self::PRIMARY;
    pub const SELECT_HOVER: Color = Self::PANEL;
    pub const PRIMARY_HOVER: Color = 0x0e86ff;
    pub const ACCENT_BLUE: Color = 0x26bbff;
    pub const ACCENT_GREEN: Color = 0x8bc24a;
}
