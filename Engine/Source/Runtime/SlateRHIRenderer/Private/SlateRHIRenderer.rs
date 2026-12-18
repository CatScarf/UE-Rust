use slate_core::font;
use slate_core::{Color, FSlateDrawElement as Draw, FSlateWindowElementList, Point, Rect};
use std::{collections::HashMap, fs, path::Path};

use std::sync::Arc;

#[path = "SlateRHIRenderingPolicy.rs"]
mod policy;
#[path = "FX/SlateRHIPostBufferBlur.rs"]
pub mod post_buffer_blur;
#[path = "SlateRHIResourceManager.rs"]
mod resources;

struct FRoundedBoxShader {
    half: [f32; 2],
    pixel: [f32; 2],
    radius: f32,
    stroke: f32,
    blend: f32,
    fill: [u8; 4],
    border: [u8; 4],
}

impl FRoundedBoxShader {
    /// Interpolate the transition across a single fragment footprint.
    fn smooth(t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    }

    /// Return the signed distance from a pixel center to an inset contour.
    fn distance(&self, x: f32, y: f32, inset: f32) -> f32 {
        let radius = (self.radius - inset).max(0.);
        let dx = (x - self.half[0]).abs() - self.half[0] + inset + radius;
        let dy = (y - self.half[1]).abs() - self.half[1] + inset + radius;
        if dx.min(dy) <= 0. {
            dx.max(dy) - radius
        } else {
            (dx * dx + dy * dy).sqrt() - radius
        }
    }

    /// Approximate shader derivatives using the same aligned pixel quad as the rasterizer.
    fn sample(&self, x: i32, y: i32, origin: Point) -> ([u8; 4], f32) {
        let u = ((x - origin.x) as f32 + 0.5) * self.pixel[0];
        let v = ((y - origin.y) as f32 + 0.5) * self.pixel[1];
        let d = self.distance(u, v, 0.);
        let dx = self.distance(u + ((x ^ 1) - x) as f32 * self.pixel[0], v, 0.) - d;
        let dy = self.distance(u, v + ((y ^ 1) - y) as f32 * self.pixel[1], 0.) - d;
        let width = (dx.abs() + dy.abs()).max(f32::EPSILON);
        let outer = Self::smooth(0.5 - d / width);
        let inner = Self::smooth(0.5 - self.distance(u, v, self.stroke) / width);
        let amount = (1. - inner) * self.blend;
        let color = if amount == 0. || self.fill == self.border {
            self.fill
        } else if amount == 1. {
            self.border
        } else {
            let fill = ue_core::color::FLinearColor::from_bgra(self.fill);
            let stroke = ue_core::color::FLinearColor::from_bgra(self.border);
            ue_core::color::FLinearColor(std::array::from_fn(|i| {
                fill.0[i] * (1. - amount) + stroke.0[i] * amount
            }))
            .to_bgra()
        };
        (color, outer.max(inner))
    }
}

struct CachedImage {
    sprites: Vec<policy::MaskedSprite>,
    mips: Vec<image_wrapper::FImage>,
    source: Arc<slate_core::FObjectThumbnail>,
    image: image_wrapper::FImage,
    visible: bool,
}

#[derive(Hash, PartialEq, Eq)]
struct BrushKey {
    source: slate_core::style_set::FSlateVectorImageBrush,
    width: u32,
    height: u32,
    tint: Color,
}

#[derive(Default)]
pub struct FSlateRHIRenderer {
    preview: Option<resources::FSlateTextureResource>,
    brushes: HashMap<BrushKey, Vec<[u8; 4]>>,
    pixels: Vec<u8>,
    cached: slate_core::FSlateCachedElementData,
    repainted_pixels: usize,
    images: Vec<CachedImage>,
    stride: usize,
    clip: Rect,
    glyphs: HashMap<(char, u16, font::Typeface), font::Glyph>,
}

impl FSlateRHIRenderer {
    /// Report the physical area replayed by the last retained window submission.
    pub fn repainted_pixels(&self) -> usize {
        self.repainted_pixels
    }

    /// Consume a physical window list and repaint the damaged area in original painter order.
    pub fn draw_window(&mut self, list: FSlateWindowElementList) -> Result<&[u8], String> {
        let damage = self.cached.invalidated(&list);
        self.repainted_pixels = 0;
        if !damage.is_empty() {
            self.cached.clear();
        }
        for rect in damage {
            self.repainted_pixels += rect.width() as usize * rect.height() as usize;
            self.repaint(&list, rect)
                .map_err(|e| format!("Repaint Slate window: {e}"))?;
        }
        self.cached.store(list);
        Ok(&self.pixels)
    }

    /// Render a borrowed list without retaining any commands.
    pub fn draw(&mut self, list: &FSlateWindowElementList) -> Result<&[u8], String> {
        self.cached.clear();
        self.repaint(list, list.bounds)
            .map_err(|e| format!("Paint Slate surface: {e}"))?;
        Ok(&self.pixels)
    }

    /// Reconstruct the affected pixels from transparent black using all intersecting layers.
    fn repaint(&mut self, list: &FSlateWindowElementList, damage: Rect) -> Result<(), String> {
        self.stride = list.bounds.width() as usize * 4;
        self.pixels
            .resize(self.stride * list.bounds.height() as usize, 0);
        if damage == list.bounds {
            self.pixels.fill(0);
        } else {
            for row in self.overlay_rows(damage) {
                self.pixels[row].fill(0);
            }
        }
        for image in &mut self.images {
            image.visible = false;
        }
        let mut backdrop = Vec::new();
        for (index, (clip, element)) in list.elements.iter().enumerate() {
            if let Some((first, rect, _)) = list.overlay
                && first == index
            {
                for row in self.overlay_rows(rect) {
                    backdrop.extend_from_slice(&self.pixels[row]);
                }
            }
            self.clip = *clip;
            self.clip.clip(damage);
            if damage != list.bounds
                && let Draw::Image(_, source, _) | Draw::Sprite(_, source) = element
                && let Some(image) = self
                    .images
                    .iter_mut()
                    .find(|i| Arc::ptr_eq(&i.source, source))
            {
                image.visible = true;
            }
            let coverage = element.coverage(self.clip);
            if coverage.width() <= 0 || coverage.height() <= 0 {
                continue;
            }
            match element {
                Draw::Image(r, source, channel) => self
                    .image(*r, source, Some(*channel))
                    .map_err(|e| format!("Thumbnail rendering failed: {e}"))?,
                Draw::Sprite(r, source) => self
                    .image(*r, source, None)
                    .map_err(|e| format!("Render billboard: {e}"))?,
                Draw::Brush(r, source, tint) => self
                    .brush(*r, *source, *tint)
                    .map_err(|e| format!("Slate brush {}: {e}", source.path))?,
                Draw::Gradient(r, g) => self.gradient(*r, g),
                Draw::Viewport(r) => self.fill(*r, 0),
                Draw::RoundedBox(r, c, radius, opacity, size) => {
                    self.rounded(*r, [*c, *c], *radius, 0., *opacity, *size)
                }
                Draw::OutlinedBox(r, c, b, radius, thickness) => self.rounded(
                    *r,
                    [*c, *b],
                    *radius,
                    *thickness,
                    255,
                    [r.width() as f32, r.height() as f32],
                ),
                Draw::Box(r, c) => self.fill(*r, *c | 0xff000000),
                Draw::Line(a, b, c) => self.line(*a, *b, *c),
                Draw::Font(p, s, info, c) => self
                    .text(*p, s, info.pixels(), *c, info.typeface)
                    .map_err(|e| format!("Failed to draw styled text {s}: {e}"))?,
                Draw::Text(p, s, h, c) => self
                    .text(*p, s, *h, *c, font::Typeface::Regular)
                    .map_err(|e| format!("Failed to draw {s}: {e}"))?,
                Draw::Triangle(points, c) => self.triangle(*points, *c),
            }
        }
        if let Some((_, rect, opacity)) = list.overlay
            && !backdrop.is_empty()
        {
            let alpha = u16::from(opacity);
            let mut source = backdrop.into_iter();
            for row in self.overlay_rows(rect) {
                for (dst, base) in self.pixels[row].iter_mut().zip(&mut source) {
                    *dst = ((u16::from(*dst) * alpha + u16::from(base) * (255 - alpha) + 127) / 255)
                        as u8;
                }
            }
        }
        self.images.retain(|image| image.visible);
        Ok(())
    }

    /// Limit transient window compositing to its visible premultiplied BGRA scanlines.
    fn overlay_rows(&self, rect: Rect) -> impl Iterator<Item = std::ops::Range<usize>> + use<> {
        let stride = self.stride;
        let height = self.pixels.len().checked_div(stride).unwrap_or(0) as i32;
        let mut area = rect;
        area.clip(Rect::new(0, 0, (stride / 4) as i32, height));
        (area.min.y..area.max.y)
            .filter(move |_| area.width() > 0)
            .map(move |y| {
                let start = y as usize * stride + area.min.x as usize * 4;
                start..start + area.width() as usize * 4
            })
    }

    /// Sample along the full gradient axis even when a parent clips the visible region.
    fn gradient(&mut self, r: Rect, g: &slate_core::FSlateGradientElement) {
        let mut visible = r;
        visible.clip(self.clip);
        if visible.width() <= 0 || visible.height() <= 0 {
            return;
        }
        let (start, end, origin, len) = if g.vertical_stops {
            (visible.min.x, visible.max.x, r.min.x, r.width())
        } else {
            (visible.min.y, visible.max.y, r.min.y, r.height())
        };
        let ramp: Vec<_> = (start..end)
            .map(|axis| g.sample(((axis - origin) as f32 + 0.5) / len as f32))
            .collect();
        for y in visible.min.y..visible.max.y {
            for x in visible.min.x..visible.max.x {
                let axis = if g.vertical_stops { x } else { y };
                let src = ramp[(axis - start) as usize];
                let at = y as usize * self.stride + x as usize * 4;
                Self::over(&mut self.pixels[at..at + 4], src);
            }
        }
    }

    /// Composite a premultiplied BGRA sample over the existing Slate layer.
    fn over(pixel: &mut [u8], src: [u8; 4]) {
        let inv = 255 - u16::from(src[3]);
        for (dst, s) in pixel.iter_mut().zip(src) {
            *dst = s.saturating_add(((u16::from(*dst) * inv + 127) / 255) as u8);
        }
    }

    /// Composite cached premultiplied Starship pixels at the physical brush size.
    fn brush(
        &mut self,
        r: Rect,
        source: slate_core::style_set::FSlateVectorImageBrush,
        tint: Color,
    ) -> Result<(), String> {
        let mut visible = r;
        visible.clip(self.clip);
        if visible.width() <= 0
            || visible.height() <= 0
            || std::env::var_os("UE_ENGINE_DIR").is_none_or(|s| s.is_empty())
        {
            return Ok(());
        }
        let width = r.width() as u32;
        let height = r.height() as u32;
        let key = BrushKey {
            source,
            width,
            height,
            tint,
        };
        let pixels = match self.brushes.entry(key) {
            std::collections::hash_map::Entry::Vacant(entry) => entry.insert(
                source
                    .rasterize(width, height, tint)
                    .map_err(|e| format!("Rasterize: {e}"))?,
            ),
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
        };
        for y in visible.min.y..visible.max.y {
            for x in visible.min.x..visible.max.x {
                let src = pixels[((y - r.min.y) * r.width() + x - r.min.x) as usize];
                let start = y as usize * self.stride + x as usize * 4;
                Self::over(&mut self.pixels[start..start + 4], src);
            }
        }
        Ok(())
    }

    /// Composite a cached thumbnail inside the visible part of its original destination.
    fn image(
        &mut self,
        r: Rect,
        source: &Arc<slate_core::FObjectThumbnail>,
        channel: Option<slate_core::EImageChannel>,
    ) -> Result<(), String> {
        let mut visible = r;
        visible.clip(self.clip);
        if visible.width() <= 0 || visible.height() <= 0 {
            return Ok(());
        }
        let index = if let Some(i) = self
            .images
            .iter()
            .position(|c| Arc::ptr_eq(source, &c.source))
        {
            i
        } else {
            let image = image_wrapper::FImage::decode(source)
                .map_err(|e| format!("Failed to decompress thumbnail: {e}"))?;
            self.images.push(CachedImage {
                sprites: Vec::new(),
                mips: Vec::new(),
                source: Arc::clone(source),
                image,
                visible: true,
            });
            self.images.len() - 1
        };
        self.images[index].visible = true;
        let cached = &mut self.images[index];
        let Some(channel) = channel else {
            let lod = cached
                .sprite_lod(r.width(), r.height())
                .map_err(|e| format!("Select sprite level: {e}"))?;
            if let Some(sprite) = cached.masked_sprite(r.width(), r.height(), lod) {
                sprite.blit(r, visible, &mut self.pixels, self.stride);
                return Ok(());
            }
            for y in visible.min.y..visible.max.y {
                let v = ((y - r.min.y) as f32 + 0.5) / r.height() as f32;
                for x in visible.min.x..visible.max.x {
                    let u = ((x - r.min.x) as f32 + 0.5) / r.width() as f32;
                    if let Some(pixel) = cached.sprite([u, v], lod) {
                        let offset = y as usize * self.stride + x as usize * 4;
                        self.pixels[offset..offset + 4].copy_from_slice(&pixel);
                    }
                }
            }
            return Ok(());
        };
        let image = &cached.image;
        for y in visible.min.y..visible.max.y {
            let row = (y - r.min.y) as usize * image.height / r.height() as usize;
            for x in visible.min.x..visible.max.x {
                let column = (x - r.min.x) as usize * image.width / r.width() as usize;
                let sample = channel.sample(image.pixels[row * image.width + column]);
                let offset = y as usize * self.stride + x as usize * 4;
                let alpha = u32::from(sample[3]);
                for (d, s) in self.pixels[offset..offset + 3].iter_mut().zip(sample) {
                    *d = ((u32::from(*d) * (255 - alpha) + u32::from(s) * alpha + 127) / 255) as u8;
                }
                let a = u32::from(self.pixels[offset + 3]);
                self.pixels[offset + 3] = (a + (255 - a) * alpha / 255) as u8;
            }
        }
        Ok(())
    }

    /// Write the exact RGB channels sent for presentation.
    pub fn capture(&self, path: &Path, frame: &[u8]) -> Result<(), String> {
        if self.stride == 0 || self.pixels.is_empty() || frame.len() != self.pixels.len() {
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
        let data: Vec<_> = frame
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
        let pixel = color.to_le_bytes();
        self.pixels[offset..end].as_chunks_mut::<4>().0.fill(pixel);
        for row in 1..r.height() as usize {
            self.pixels
                .copy_within(offset..end, offset + row * self.stride);
        }
    }

    /// Evaluate one rounded brush at device pixel centers, retaining fractional stroke widths.
    fn rounded(
        &mut self,
        r: Rect,
        [fill, border]: [Color; 2],
        radius: f32,
        thickness: f32,
        opacity: u8,
        size: [f32; 2],
    ) {
        let mut visible = r;
        visible.clip(self.clip);
        if visible.width() <= 0 || visible.height() <= 0 {
            return;
        }
        if size.iter().any(|v| *v <= 0.) || opacity == 0 {
            return;
        }
        // Pixel centers interpolate the original brush dimensions across snapped vertices.
        let pixel = [size[0] / r.width() as f32, size[1] / r.height() as f32];
        let width = pixel[0].max(pixel[1]);
        let half = size.map(|v| v * 0.5);
        let radius = radius.max(0.).min(half[0]).min(half[1]);
        let stroke = thickness.max(width);
        let edge = ((radius.max(stroke) + width) / pixel[0].min(pixel[1])).ceil() as i32;
        let center = Rect::new(
            r.min.x + edge,
            r.min.y + edge,
            r.max.x - edge,
            r.max.y - edge,
        );
        let color = fill | 0xff000000;
        let shade = FRoundedBoxShader {
            half,
            radius,
            stroke,
            pixel,
            blend: FRoundedBoxShader::smooth(thickness / width),
            fill: color.to_le_bytes(),
            border: (border | 0xff000000).to_le_bytes(),
        };
        if opacity != 255 {
            let alpha = f32::from(opacity) / 255.;
            for y in visible.min.y..visible.max.y {
                for x in visible.min.x..visible.max.x {
                    let (source, coverage) = shade.sample(x, y, r.min);
                    self.blend_box_pixel(x, y, source, coverage * alpha);
                }
            }
            return;
        }
        for y in visible.min.y..visible.max.y {
            let left = center.min.x.clamp(visible.min.x, visible.max.x);
            let right = center.max.x.clamp(left, visible.max.x);
            if right > left {
                let flat = if y >= center.min.y && y < center.max.y {
                    color
                } else {
                    let (pixel, _) = shade.sample(left, y, r.min);
                    u32::from_le_bytes(pixel)
                };
                self.fill(Rect::new(left, y, right, y + 1), flat);
            }
            let middle = y >= center.min.y && y < center.max.y;
            let margin = if middle {
                (stroke / pixel[0]).ceil() as i32 + 1
            } else {
                edge
            };
            let start = (r.min.x + margin).clamp(visible.min.x, left);
            let end = (r.max.x - margin).clamp(right, visible.max.x);
            if middle {
                self.fill(Rect::new(start, y, left, y + 1), color);
                self.fill(Rect::new(right, y, end, y + 1), color);
            }
            for x in (visible.min.x..start).chain(end..visible.max.x) {
                let (source, coverage) = shade.sample(x, y, r.min);
                self.blend_box_pixel(x, y, source, coverage);
            }
        }
    }

    /// Composite straight brush tint into the premultiplied Slate surface.
    fn blend_box_pixel(&mut self, x: i32, y: i32, source: [u8; 4], coverage: f32) {
        let at = y as usize * self.stride + x as usize * 4;
        for (dst, src) in self.pixels[at..at + 4].iter_mut().zip(source) {
            *dst = ((*dst as f32) * (1. - coverage) + src as f32 * coverage).round() as u8;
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
            self.fill(Rect::new(l.min(r), y, l.max(r), y + 1), color | 0xff000000);
        }
    }

    /// Apply font atlas coverage to display-encoded SDR colors before compositing the viewport.
    fn glyph_pixel(pixel: &mut [u8], color: [u8; 4], coverage: u8) {
        let alpha = u32::from(coverage);
        let inverse = 255 - alpha;
        for (dst, src) in pixel.iter_mut().zip([color[0], color[1], color[2], 255]) {
            *dst = ((u32::from(*dst) * inverse + u32::from(src) * alpha + 127) / 255) as u8;
        }
    }

    /// Visit the same cached glyph origins for rendering and overlay overlap checks.
    fn visit_run(
        glyphs: &mut HashMap<(char, u16, font::Typeface), font::Glyph>,
        p: Point,
        text: &str,
        size: u16,
        typeface: font::Typeface,
        mut visit: impl FnMut(i32, i32, &font::Glyph) -> bool,
    ) -> Result<bool, String> {
        let mut x = p.x;
        let fonts = font::FCompositeFont::initialize().map_err(|e| format!("Resolve run: {e}"))?;
        let mut prev = None;
        for ch in text.chars() {
            let (kern, _) = font::FSlateFontRenderer::step(fonts, prev, ch, size, typeface)
                .map_err(|e| format!("Position glyph: {e}"))?;
            x += kern;
            prev = Some(ch);
            let m = match glyphs.entry((ch, size, typeface)) {
                std::collections::hash_map::Entry::Vacant(entry) => entry.insert(
                    font::FSlateFontRenderer::rasterize(ch, size, typeface)
                        .map_err(|e| format!("Failed to cache {ch}: {e}"))?,
                ),
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            };
            let left = x + m.left;
            let top = p.y - m.top;
            if visit(left, top, m) {
                return Ok(true);
            }
            x += m.advance;
        }
        Ok(false)
    }

    /// Blend coverage masks onto the current background at snapped advances.
    fn text(
        &mut self,
        p: Point,
        text: &str,
        size: u16,
        color: Color,
        typeface: font::Typeface,
    ) -> Result<(), String> {
        let rgb = color.to_le_bytes();
        Self::visit_run(&mut self.glyphs, p, text, size, typeface, |left, top, m| {
            for (i, &alpha) in m.mask.iter().enumerate() {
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
                Self::glyph_pixel(&mut self.pixels[offset..offset + 4], rgb, alpha);
            }
            false
        })
        .map_err(|e| format!("Draw glyph run: {e}"))?;
        Ok(())
    }
}
