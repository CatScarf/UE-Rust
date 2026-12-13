#[path = "CompositeFont.rs"]
mod composite;
pub use composite::FCompositeFont;

pub struct Glyph {
    pub width: usize,
    pub left: i32,
    pub top: i32,
    pub advance: i32,
    pub advance_quarters: i32,
    pub mask: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FSlateFontInfo {
    pub points: u16,
    pub dpi: u32,
    pub bold: bool,
}

impl FSlateFontInfo {
    pub const NORMAL: Self = Self {
        points: 10,
        dpi: 96,
        bold: false,
    };
    pub const NORMAL_BOLD: Self = Self {
        bold: true,
        ..Self::NORMAL
    };
    pub const SMALL: Self = Self {
        points: 8,
        ..Self::NORMAL
    };

    /// Round only after applying the monitor scale to the requested point size.
    pub fn pixels(self) -> u16 {
        ((u64::from(self.points) * u64::from(self.dpi) + 36) / 72).clamp(1, 4096) as u16
    }
}

pub struct FSlateFontRenderer;

impl FSlateFontRenderer {
    /// Apply kerning only to adjacent characters from the same font.
    pub fn kerning(
        font: &FCompositeFont,
        prev: Option<char>,
        ch: char,
        size: u16,
        bold: bool,
    ) -> i32 {
        let Some(left) = prev else { return 0 };
        let face = font.face(ch, bold);
        if !std::ptr::eq(face, font.face(left, bold)) {
            return 0;
        }
        (face
            .horizontal_kern(left, ch, f32::from(size))
            .unwrap_or(0.)
            * 4.)
            .round() as i32
    }

    /// Measure the same quarter-pixel advances and baseline used by the renderer.
    pub fn measure(text: &str, info: FSlateFontInfo) -> Option<(i32, i32, i32)> {
        let font = FCompositeFont::current()?;
        let size = info.pixels();
        let px = f32::from(size);
        let line = font.face('M', info.bold).horizontal_line_metrics(px)?;
        let mut advance = 0;
        let mut prev = None;
        for ch in text.chars() {
            let metrics = font.face(ch, info.bold).metrics(ch, px);
            advance += Self::kerning(font, prev, ch, size, info.bold)
                + (metrics.advance_width * 4.).round() as i32;
            prev = Some(ch);
        }
        Some((
            (advance + 2) / 4,
            line.new_line_size.ceil() as i32,
            line.ascent.round() as i32,
        ))
    }

    /// Rasterize a coverage mask with its origin relative to the text baseline.
    pub fn rasterize(ch: char, size: u16, bold: bool) -> Result<Glyph, String> {
        let font = FCompositeFont::initialize().map_err(|e| format!("Resolve {ch}: {e}"))?;
        let (m, mask) = font.face(ch, bold).rasterize(ch, f32::from(size));
        Ok(Glyph {
            width: m.width,
            left: m.xmin,
            top: m.ymin + m.height as i32,
            advance: m.advance_width.round() as i32,
            advance_quarters: (m.advance_width * 4.).round() as i32,
            mask,
        })
    }
}

/// Rasterize the regular face at a physical pixel size.
pub fn rasterize(ch: char, size: u16) -> Result<Glyph, String> {
    FSlateFontRenderer::rasterize(ch, size, false).map_err(|e| format!("Regular glyph {ch}: {e}"))
}
