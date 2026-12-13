use fontdue::{Font, Metrics};
use slate_core::{Color, FSlateDrawElement as Draw, FSlateWindowElementList, Point, Rect};
use std::{collections::HashMap, fs, path::Path};

pub struct FSlateRHIRenderer {
    pixels: Vec<u8>,
    stride: usize,
    clip: Rect,
    font: Font,
    symbols: Font,
    glyphs: HashMap<(char, u16), (Metrics, Vec<u8>)>,
}

impl FSlateRHIRenderer {
    /// Load the desktop typeface once and cache rasterized glyphs across frames.
    pub fn new(path: &Path) -> Result<Self, String> {
        let bytes =
            fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        let font = Font::from_bytes(bytes, Default::default())
            .map_err(|e| format!("Invalid font {}: {e}", path.display()))?;
        let symbol_path = path.with_file_name("seguisym.ttf");
        let data = fs::read(&symbol_path)
            .map_err(|e| format!("Failed to read {}: {e}", symbol_path.display()))?;
        let symbols = Font::from_bytes(data, Default::default())
            .map_err(|e| format!("Invalid symbol font: {e}"))?;
        Ok(Self {
            font,
            symbols,
            glyphs: HashMap::new(),
            pixels: Vec::new(),
            stride: 0,
            clip: Rect::default(),
        })
    }

    /// Rasterize elements in painter order into a tightly packed BGRA image.
    pub fn draw(&mut self, list: &FSlateWindowElementList) {
        self.stride = list.bounds.width() as usize * 4;
        self.pixels
            .resize(self.stride * list.bounds.height() as usize, 0);
        self.pixels.fill(0);
        for (clip, element) in &list.elements {
            self.clip = *clip;
            match element {
                Draw::Box(r, c) => self.fill(*r, *c),
                Draw::Line(a, b, c) => self.line(*a, *b, *c),
                Draw::Text(p, s, h, c) => self.text(*p, s, *h, *c),
                Draw::Triangle(points, c) => self.triangle(*points, *c),
            }
        }
    }

    /// Upload the current draw buffer to the native swap chain.
    pub fn present(&self, viewport: &rhi::FRHIViewport) -> Result<(), String> {
        viewport
            .present(&self.pixels)
            .map_err(|e| format!("Slate presentation failed: {e}"))
    }

    /// Write the exact RGB channels sent for presentation.
    pub fn capture(&self, path: &Path) -> Result<(), String> {
        if self.stride == 0 || self.pixels.is_empty() {
            return Err("No rendered frame available".into());
        }
        let file = fs::File::create_new(path)
            .map_err(|e| format!("Failed to create {}: {e}", path.display()))?;
        let mut encoder = png::Encoder::new(
            file,
            (self.stride / 4) as u32,
            (self.pixels.len() / self.stride) as u32,
        );
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("Failed to write PNG header: {e}"))?;
        let data: Vec<_> = self
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0]])
            .collect();
        writer
            .write_image_data(&data)
            .map_err(|e| format!("Failed to save image: {e}"))?;
        writer
            .finish()
            .map_err(|e| format!("Failed to flush image: {e}"))
    }

    /// Fill the first scanline and duplicate it for the remaining rows.
    fn fill(&mut self, mut r: Rect, color: Color) {
        r.clip(self.clip);
        if r.width() <= 0 || r.height() <= 0 {
            return;
        }
        let offset = r.min.y as usize * self.stride + 4 * r.min.x as usize;
        let end = offset + 4 * r.width() as usize;
        let pixel = (color | 0xff000000).to_le_bytes();
        self.pixels[offset..end].as_chunks_mut::<4>().0.fill(pixel);
        for row in 1..r.height() as usize {
            self.pixels
                .copy_within(offset..end, offset + row * self.stride);
        }
    }

    /// Step along the major axis and clip individual samples.
    fn line(&mut self, a: Point, b: Point, c: Color) {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let n = dx.abs().max(dy.abs()).max(1);
        for i in 0..=n {
            let p = Point {
                x: a.x + dx * i / n,
                y: a.y + dy * i / n,
            };
            if self.clip.contains(p) {
                let offset = p.y as usize * self.stride + p.x as usize * 4;
                self.pixels[offset..offset + 4].copy_from_slice(&(c | 0xff000000).to_le_bytes());
            }
        }
    }

    /// Interpolate both active triangle edges at each scanline center.
    fn triangle(&mut self, mut points: [Point; 3], color: Color) {
        points.sort_by_key(|p| p.y);
        let [a, b, c] = points;
        for y in a.y.max(self.clip.min.y)..c.y.min(self.clip.max.y) {
            let edge = |p: Point, q: Point| {
                (p.x as f32 + (q.x - p.x) as f32 * ((y - p.y) as f32 + 0.5) / (q.y - p.y) as f32)
                    .round() as i32
            };
            let l = edge(a, c);
            let r = if y < b.y { edge(a, b) } else { edge(b, c) };
            self.fill(Rect::new(l.min(r), y, l.max(r), y + 1), color);
        }
    }

    /// Blend coverage masks onto the current background at fractional advances.
    fn text(&mut self, p: Point, text: &str, size: u16, color: Color) {
        let mut x = p.x as f32;
        let rgb = color.to_le_bytes();
        for ch in text.chars() {
            let (m, mask) = self.glyphs.entry((ch, size)).or_insert_with(|| {
                let face = if self.font.has_glyph(ch) {
                    &self.font
                } else {
                    &self.symbols
                };
                face.rasterize(ch, size as f32)
            });
            let left = x.round() as i32 + m.xmin;
            let top = p.y - m.height as i32 - m.ymin;
            for (i, &alpha) in mask.iter().enumerate() {
                if alpha == 0 {
                    continue;
                }
                let pt = Point {
                    x: left + (i % m.width) as i32,
                    y: top + (i / m.width) as i32,
                };
                if !self.clip.contains(pt) {
                    continue;
                }
                let offset = pt.y as usize * self.stride + pt.x as usize * 4;
                for (dst, &src) in self.pixels[offset..offset + 3].iter_mut().zip(&rgb) {
                    *dst = ((u32::from(*dst) * (255 - u32::from(alpha))
                        + u32::from(src) * u32::from(alpha)
                        + 127)
                        / 255) as u8;
                }
            }
            x += m.advance_width;
        }
    }
}
