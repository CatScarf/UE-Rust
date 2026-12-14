#[path = "CompositeFont.rs"]
mod composite;
pub use composite::FCompositeFont;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Typeface {
    Regular,
    Bold,
    Italic,
    Mono,
}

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
    pub typeface: Typeface,
}

impl FSlateFontInfo {
    pub const NORMAL: Self = Self {
        points: 10,
        dpi: 96,
        typeface: Typeface::Regular,
    };
    pub const LOG: Self = Self {
        points: 9,
        typeface: Typeface::Mono,
        ..Self::NORMAL
    };
    pub const NORMAL_BOLD: Self = Self {
        typeface: Typeface::Bold,
        ..Self::NORMAL
    };
    pub const SMALL: Self = Self {
        points: 8,
        ..Self::NORMAL
    };

    pub const SMALL_BOLD: Self = Self {
        typeface: Typeface::Bold,
        ..Self::SMALL
    };
    pub const HINT: Self = Self {
        typeface: Typeface::Italic,
        ..Self::SMALL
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
        typeface: Typeface,
    ) -> i32 {
        let Some(left) = prev else { return 0 };
        let face = font.face(ch, typeface);
        if !std::ptr::eq(face, font.face(left, typeface)) {
            return 0;
        }
        (face
            .horizontal_kern(left, ch, f32::from(size))
            .unwrap_or(0.)
            * 4.)
            .round() as i32
    }

    /// Find the nearest UTF-8 insertion boundary using the same advances as painting.
    pub fn character_at_offset(text: &str, info: FSlateFontInfo, offset: i32) -> Option<usize> {
        let font = FCompositeFont::current()?;
        let size = info.pixels();
        let mut prev = None;
        let mut pen = 0_i64;
        for (index, ch) in text.char_indices() {
            let kern = Self::kerning(font, prev, ch, size, info.typeface);
            let metrics = font.face(ch, info.typeface).metrics(ch, f32::from(size));
            let next = pen + i64::from(kern) + (metrics.advance_width * 4.).round() as i64;
            if i64::from(offset) * 8 < pen + next {
                return Some(index);
            }
            pen = next;
            prev = Some(ch);
        }
        Some(text.len())
    }

    /// Measure the same quarter-pixel advances and baseline used by the renderer.
    pub fn measure(text: &str, info: FSlateFontInfo) -> Option<(i32, i32, i32)> {
        let font = FCompositeFont::current()?;
        let size = info.pixels();
        let px = f32::from(size);
        let line = font.face('M', info.typeface).horizontal_line_metrics(px)?;
        let mut advance = 0;
        let mut prev = None;
        for ch in text.chars() {
            let metrics = font.face(ch, info.typeface).metrics(ch, px);
            advance += Self::kerning(font, prev, ch, size, info.typeface)
                + (metrics.advance_width * 4.).round() as i32;
            prev = Some(ch);
        }
        Some((
            (advance + 2) / 4,
            line.new_line_size.ceil() as i32,
            line.ascent.round() as i32,
        ))
    }

    /// Remove the central glyph first, then alternate toward the left and right edges.
    pub fn middle_ellipsis_range(advances: &[i32], mut excess: i64) -> std::ops::Range<usize> {
        let center = advances.len() / 2;
        let mut skip = center..center;
        for step in 0..advances.len() {
            if excess <= 0 {
                break;
            }
            let index = if step % 2 == 0 {
                skip.end += 1;
                skip.end - 1
            } else {
                skip.start -= 1;
                skip.start
            };
            excess -= i64::from(advances[index]);
        }
        skip
    }

    /// Shorten one line using the physical glyph advances of the original run.
    pub fn middle_ellipsis(text: &str, info: FSlateFontInfo, width: i32) -> Option<String> {
        if text.contains(['\r', '\n']) || Self::measure(text, info)?.0 <= width {
            return None;
        }
        let font = FCompositeFont::current()?;
        let size = info.pixels();
        let marker = '…';
        let advance = |ch| {
            (font
                .face(ch, info.typeface)
                .metrics(ch, f32::from(size))
                .advance_width
                * 4.)
                .round() as i32
        };
        let mut previous = None;
        let advances: Vec<_> = text
            .chars()
            .map(|ch| {
                let value = Self::kerning(font, previous, ch, size, info.typeface) + advance(ch);
                previous = Some(ch);
                value
            })
            .collect();
        let excess = advances.iter().copied().map(i64::from).sum::<i64>()
            + i64::from(advance(marker))
            - 4 * i64::from(width);
        let skip = Self::middle_ellipsis_range(&advances, excess);
        let byte = |n| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
        Some(format!(
            "{}{marker}{}",
            &text[..byte(skip.start)],
            &text[byte(skip.end)..]
        ))
    }

    /// Rasterize a coverage mask with its origin relative to the text baseline.
    pub fn rasterize(ch: char, size: u16, typeface: Typeface) -> Result<Glyph, String> {
        let font = FCompositeFont::initialize().map_err(|e| format!("Resolve {ch}: {e}"))?;
        let (m, mask) = font.face(ch, typeface).rasterize(ch, f32::from(size));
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
    FSlateFontRenderer::rasterize(ch, size, Typeface::Regular)
        .map_err(|e| format!("Regular glyph {ch}: {e}"))
}
