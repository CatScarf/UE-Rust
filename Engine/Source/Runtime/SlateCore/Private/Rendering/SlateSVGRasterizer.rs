use image_wrapper::FImage;

pub(crate) struct FSlateSVGRasterizer;

impl FSlateSVGRasterizer {
    /// Resolve forward paint references before the single-pass NanoSVG shape parser runs.
    fn definitions_first(source: &str) -> std::borrow::Cow<'_, str> {
        use std::borrow::Cow;
        let Some(root) = source
            .find("<svg")
            .and_then(|i| source[i..].find('>').map(|j| i + j + 1))
        else {
            return Cow::Borrowed(source);
        };
        let mut rest = &source[root..];
        if !rest.contains("<defs") {
            return Cow::Borrowed(source);
        }
        let mut header = String::from(&source[..root]);
        let mut shapes = String::new();
        while let Some(index) = rest.find("<defs") {
            let block = &rest[index..];
            let Some(close) = block.find("</defs>") else {
                break;
            };
            if block["<defs".len()..close].contains("<defs") {
                break;
            }
            let end = close + "</defs>".len();
            shapes.push_str(&rest[..index]);
            header.push_str(&block[..end]);
            rest = &block[end..];
        }
        header.push_str(&shapes);
        header.push_str(rest);
        Cow::Owned(header)
    }

    /// Parse mounted Slate SVGs in CSS pixel units at the reference DPI.
    pub(crate) fn rasterize(bytes: &[u8], width: u32, height: u32) -> Result<FImage, String> {
        let source = std::str::from_utf8(bytes).map_err(|e| format!("SVG text: {e}"))?;
        let source = Self::definitions_first(source.trim_start_matches('\u{feff}'));
        let image = nsvg::parse_str(&source, nsvg::Units::Pixel, 96.)
            .map_err(|e| format!("NanoSVG parse: {e}"))?;
        let (w, h) = (image.width(), image.height());
        if !(w.is_finite() && h.is_finite() && w > 0. && h > 0.) {
            return Err(format!("Invalid SVG extent {w}x{h}"));
        }
        // The binding scales uniformly. Preserve detail on both axes before fitting the brush.
        let scale = (width as f32 / w).max(height as f32 / h);
        let (x, y) = (w * scale, h * scale);
        if !scale.is_finite()
            || !(1.0..=i32::MAX as f32 / 4.).contains(&(x * y))
            || x < 1.
            || y < 1.
        {
            return Err(format!("Invalid SVG raster extent {x}x{y}"));
        }
        let (width, height, rgba) = image
            .rasterize_to_raw_rgba(scale)
            .map_err(|e| format!("NanoSVG raster: {e}"))?;
        if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
            return Err(format!("Invalid SVG output {width}x{height}"));
        }
        let pixels = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| [p[2], p[1], p[0], p[3]])
            .collect();
        Ok(FImage {
            width: width as usize,
            height: height as usize,
            pixels,
        })
    }
}
