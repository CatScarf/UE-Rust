#[path = "FontCacheFreeType.rs"]
mod cache;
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
        let unscaled = (u64::from(self.points) * 64 * 96 + 36) / 72;
        let scale = (u64::from(self.dpi) * 65536 + 48) / 96;
        let scaled = (unscaled * scale + 32768) >> 16;
        ((scaled + 32) >> 6).clamp(1, 4096) as u16
    }
}

pub struct FSlateFontRenderer;

impl FSlateFontRenderer {
    /// Resolve the pair adjustment and advance used by both layout and paint.
    pub fn step(
        font: &'static FCompositeFont,
        prev: Option<char>,
        ch: char,
        size: u16,
        typeface: Typeface,
    ) -> Result<(i32, i32), String> {
        font.with_cache(|cache| cache.step(prev, ch, size, typeface))
            .map_err(|e| format!("Position {ch}: {e}"))
    }

    /// Keep font failures observable at optional layout boundaries.
    fn layout<T>(run: impl FnOnce(&mut cache::FFreeTypeCache) -> Result<T, String>) -> Option<T> {
        match FCompositeFont::current()?.with_cache(run) {
            Ok(v) => Some(v),
            Err(error) => {
                tracing::error!(%error,"Slate text layout failed");
                None
            }
        }
    }

    /// Find the nearest UTF-8 insertion boundary along the measured run.
    pub fn character_at_offset(text: &str, info: FSlateFontInfo, offset: i32) -> Option<usize> {
        Self::layout(|cache| {
            let mut pen = 0i64;
            let mut previous = None;
            for (index, ch) in text.char_indices() {
                let (k, a) = cache
                    .step(previous, ch, info.pixels(), info.typeface)
                    .map_err(|e| format!("Hit test {ch}: {e}"))?;
                let next = pen + i64::from(k + a);
                if i64::from(offset) * 2 < pen + next {
                    return Ok(index);
                }
                previous = Some(ch);
                pen = next;
            }
            Ok(text.len())
        })
    }

    /// Return the snapped width, primary height and baseline of a single line.
    pub fn measure(text: &str, info: FSlateFontInfo) -> Option<(i32, i32, i32)> {
        Self::layout(|cache| {
            let size = info.pixels();
            let (height, baseline) = cache
                .line(size, info.typeface)
                .map_err(|e| format!("Line metrics: {e}"))?;
            let mut width = 0i32;
            let mut previous = None;
            for ch in text.chars() {
                let (k, a) = cache
                    .step(previous, ch, size, info.typeface)
                    .map_err(|e| format!("Measure {ch}: {e}"))?;
                width = width.saturating_add(k + a);
                previous = Some(ch);
            }
            Ok((width, height, baseline))
        })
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
        let marker = '…';
        let (advances, excess) = Self::layout(|cache| {
            let size = info.pixels();
            let mut previous = None;
            let mut advances = Vec::with_capacity(text.len());
            let (_, mark) = cache
                .step(None, marker, size, info.typeface)
                .map_err(|e| format!("Measure ellipsis: {e}"))?;
            let mut excess = i64::from(mark) - i64::from(width);
            for ch in text.chars() {
                let (k, a) = cache
                    .step(previous, ch, size, info.typeface)
                    .map_err(|e| format!("Truncate {ch}: {e}"))?;
                advances.push(k + a);
                excess += i64::from(k + a);
                previous = Some(ch);
            }
            Ok((advances, excess))
        })?;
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
        font.with_cache(|cache| cache.rasterize(ch, size, typeface))
            .map_err(|e| format!("Rasterize {ch}: {e}"))
    }
}

/// Rasterize the regular face at a physical pixel size.
pub fn rasterize(ch: char, size: u16) -> Result<Glyph, String> {
    FSlateFontRenderer::rasterize(ch, size, Typeface::Regular)
        .map_err(|e| format!("Regular glyph {ch}: {e}"))
}
