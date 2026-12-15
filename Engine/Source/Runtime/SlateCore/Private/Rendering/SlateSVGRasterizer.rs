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

    /// Split XML attributes without treating whitespace in quoted values as a delimiter.
    fn attribute(input: &str) -> Option<(&str, &str, &str)> {
        let input = input.trim_start();
        let (key, value) = input.split_once('=')?;
        let value = value.trim_start();
        let quote = value.chars().next()?;
        if !matches!(quote, '\'' | '"') {
            return None;
        }
        let (value, tail) = value[1..].split_once(quote)?;
        Some((key.trim_end(), value, tail))
    }

    /// Apply independent axis scales to paths before NanoSVG flattens curves or expands strokes.
    fn viewport(source: &str, extent: [f32; 2], target: [u32; 2]) -> Option<String> {
        let [w, h] = extent;
        let [width, height] = target;
        let begin = source.find("<svg")? + 4;
        let end = begin + source[begin..].find('>')?;
        let mut attributes = &source[begin..end];
        let mut head = source[..begin].to_owned();
        let mut view = None;
        let mut stretch = false;
        while !attributes.trim().is_empty() {
            let (key, value, tail) = Self::attribute(attributes)?;
            match key {
                "width" | "height" => {}
                "viewBox" => view = Some(value),
                "preserveAspectRatio" => stretch = value.trim() == "none",
                _ => head.push_str(&attributes[..attributes.len() - tail.len()]),
            }
            attributes = tail;
        }
        let bounds = if let Some(view) = view {
            let mut values = view
                .split(|c: char| c.is_ascii_whitespace() || c == ',')
                .filter(|s| !s.is_empty());
            let mut bounds = [0f32; 4];
            for value in &mut bounds {
                *value = values.next()?.parse().ok()?;
            }
            if values.next().is_some()
                || !bounds.iter().all(|v| v.is_finite())
                || bounds[2] <= 0.
                || bounds[3] <= 0.
            {
                return None;
            }
            if !stretch && (bounds[2] * h - bounds[3] * w).abs() > f32::EPSILON * (bounds[2] * h) {
                return None;
            }
            bounds
        } else {
            [0., 0., w, h]
        };
        let [x, y, vw, vh] = bounds;
        head.push_str(&format!(r#" width="{width}" height="{height}" viewBox="{x} {y} {vw} {vh}" preserveAspectRatio="none""#));
        head.push_str(&source[end..]);
        Some(head)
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
        let sx = width as f32 / w;
        let sy = height as f32 / h;
        let fitted = if sx != sy {
            Self::viewport(&source, [w, h], [width, height])
        } else {
            None
        };
        let (image, scale) = if let Some(svg) = fitted {
            let parsed = nsvg::parse_str(&svg, nsvg::Units::Pixel, 96.)
                .map_err(|e| format!("Fit SVG viewport to {width}x{height}: {e}"))?;
            (parsed, 1.)
        } else {
            (image, sx.max(sy))
        };
        let (w, h) = (image.width(), image.height());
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
