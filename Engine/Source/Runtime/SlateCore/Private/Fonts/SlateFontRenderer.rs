use windows::{Win32::Graphics::Gdi::*, core::w};

pub struct Glyph {
    pub width: usize,
    pub left: i32,
    pub top: i32,
    pub advance: i32,
    pub mask: Vec<u8>,
}

/// Query one grayscale glyph using an identity transform and a DWORD-aligned buffer.
fn outline(dc: HDC, ch: char) -> Result<Glyph, String> {
    let unit = FIXED { fract: 0, value: 1 };
    let transform = MAT2 {
        eM11: unit,
        eM22: unit,
        ..Default::default()
    };
    let mut m = GLYPHMETRICS::default();
    #[allow(unsafe_code)]
    // SAFETY: The caller holds the selected font and the metrics and transform are live.
    let n =
        unsafe { GetGlyphOutlineW(dc, ch as u32, GGO_GRAY8_BITMAP, &mut m, 0, None, &transform) };
    if n == u32::MAX {
        return Err(format!("No glyph outline for {ch}"));
    }
    let mut bitmap = vec![0u8; n as usize];
    if n != 0 {
        #[allow(unsafe_code)]
        // SAFETY: The output slice has exactly the size queried from this font above.
        let written = unsafe {
            GetGlyphOutlineW(
                dc,
                ch as u32,
                GGO_GRAY8_BITMAP,
                &mut m,
                n,
                Some(bitmap.as_mut_ptr().cast()),
                &transform,
            )
        };
        if written != n {
            return Err(format!("Incomplete glyph {ch}: {written}/{n}"));
        }
    }
    let width = m.gmBlackBoxX as usize;
    let mut mask = Vec::new();
    if width > 0 {
        for row in bitmap.chunks_exact(width.next_multiple_of(4)) {
            mask.extend(
                row[..width]
                    .iter()
                    .map(|&v| (u16::from(v) * 255 / 64) as u8),
            );
        }
    }
    Ok(Glyph {
        width,
        left: m.gmptGlyphOrigin.x,
        top: m.gmptGlyphOrigin.y,
        advance: i32::from(m.gmCellIncX),
        mask,
    })
}

/// Rasterize one desktop glyph without retaining native handles between frames.
pub fn rasterize(ch: char, size: u16) -> Result<Glyph, String> {
    let name = match ch as u32 {
        0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef => w!("Microsoft YaHei UI"),
        0x2190.. => w!("Segoe UI Symbol"),
        _ => w!("Segoe UI"),
    };
    #[allow(unsafe_code)]
    // SAFETY: The memory DC is thread-local and each font name is static UTF-16.
    let dc = unsafe { CreateCompatibleDC(None) };
    if dc.is_invalid() {
        return Err("Failed to allocate font context".into());
    }
    #[allow(unsafe_code)]
    // SAFETY: The temporary font is selected only into this private DC and restored before deletion.
    unsafe {
        let font = CreateFontW(-i32::from(size), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, name);
        let result = if font.is_invalid() {
            Err(format!("Failed to create font for {ch}"))
        } else {
            let old = SelectObject(dc, font);
            let glyph = if old.is_invalid() {
                Err("Failed to select font".into())
            } else {
                let result = outline(dc, ch);
                if SelectObject(dc, old).is_invalid() {
                    Err("Failed to restore font".into())
                } else {
                    result
                }
            };
            if !DeleteObject(font).as_bool() {
                Err("Failed to release font".into())
            } else {
                glyph
            }
        };
        if !DeleteDC(dc).as_bool() {
            return Err("Failed to release glyph context".into());
        }
        result.map_err(|e| format!("Glyph rasterization failed: {e}"))
    }
}
