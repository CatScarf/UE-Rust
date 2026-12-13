use crate::{FSlateDrawElement as Element, FSlateWindowElementList, Point, Rect};

#[derive(Clone, Copy)]
pub struct FSlateLayoutTransform {
    dpi: u32,
}

impl FSlateLayoutTransform {
    pub const IDENTITY: Self = Self { dpi: 96 };

    /// Measure at the monitor's pixel size before returning logical layout units.
    pub fn measure(
        self,
        text: &str,
        mut info: crate::font::FSlateFontInfo,
    ) -> Option<(i32, i32, i32)> {
        info.dpi = self.dpi;
        let (width, height, ascent) = crate::font::FSlateFontRenderer::measure(text, info)?;
        let dpi = i64::from(self.dpi);
        let extent = |n: i32| ((i64::from(n) * 96 + dpi - 1) / dpi) as i32;
        Some((
            extent(width),
            extent(height),
            ((i64::from(ascent) * 96 + dpi / 2) / dpi) as i32,
        ))
    }

    /// Map a local pointer distance to the physical font run at the current monitor DPI.
    pub fn character_at_offset(
        self,
        text: &str,
        mut info: crate::font::FSlateFontInfo,
        x: i32,
    ) -> Option<usize> {
        info.dpi = self.dpi;
        let offset =
            ((i64::from(x.max(0)) * i64::from(self.dpi) + 48) / 96).min(i64::from(i32::MAX));
        crate::font::FSlateFontRenderer::character_at_offset(text, info, offset as i32)
    }

    /// Associate logical Slate units with a live monitor's reported density.
    pub fn new(dpi: u32) -> Result<Self, String> {
        if dpi == 0 {
            return Err("Monitor returned zero DPI".into());
        }
        Ok(Self { dpi })
    }

    /// Convert a physical event to its logical pixel, assigning half-way ties to the leading edge.
    pub fn local(self, p: Point) -> Point {
        let unit = |n: i32| ((i64::from(n) * 96 + 47).div_euclid(i64::from(self.dpi))) as i32;
        Point {
            x: unit(p.x),
            y: unit(p.y),
        }
    }

    /// Cover a physical client area including any fractional trailing logical unit.
    pub fn extent(self, w: u32, h: u32) -> (i32, i32) {
        let units = |v: u32| (u64::from(v) * 96).div_ceil(u64::from(self.dpi)) as i32;
        (units(w), units(h))
    }

    /// Scale floating-point camera data without snapping projected coordinates.
    pub fn scale(self) -> f32 {
        self.dpi as f32 / 96.
    }

    /// Snap a shared layout boundary once for both adjacent elements.
    fn pixel(self, n: i32) -> i32 {
        (i64::from(n) * i64::from(self.dpi) + 48).div_euclid(96) as i32
    }

    /// Transform a local position to its physical edge.
    fn point(self, p: Point) -> Point {
        Point {
            x: self.pixel(p.x),
            y: self.pixel(p.y),
        }
    }

    /// Convert both half-open rectangle edges using the same rounding rule.
    pub fn rect(self, r: Rect) -> Rect {
        Rect {
            min: self.point(r.min),
            max: self.point(r.max),
        }
    }

    /// Scale draw commands before rasterization and retain the canvas's logical hit grid.
    pub fn physical(
        self,
        list: &mut FSlateWindowElementList,
        w: u32,
        h: u32,
    ) -> FSlateWindowElementList {
        let mut out = FSlateWindowElementList::new(w as i32, h as i32);
        std::mem::swap(&mut out.elements, &mut list.elements);
        out.overlay = list.overlay.take().map(|(index, bounds, alpha)| {
            let mut rect = self.rect(bounds);
            rect.clip(out.bounds);
            (index, rect, alpha)
        });
        if self.dpi == 96 {
            return out;
        }
        let size = |v: u16| self.pixel(i32::from(v)).clamp(0, u16::MAX as i32) as u16;
        for (clip, element) in &mut out.elements {
            *clip = self.rect(*clip);
            clip.clip(out.bounds);
            match element {
                Element::Viewport(r)
                | Element::Gradient(r, _)
                | Element::Brush(r, ..)
                | Element::Sprite(r, ..)
                | Element::Image(r, ..)
                | Element::Box(r, _) => *r = self.rect(*r),
                Element::RoundedBox(r, _, radius) => {
                    *r = self.rect(*r);
                    *radius = size(*radius);
                }
                Element::Font(p, _, info, _) => {
                    *p = self.point(*p);
                    info.dpi = self.dpi;
                }
                Element::Text(p, _, height, _) => {
                    *p = self.point(*p);
                    *height = size(*height);
                }
                Element::Line(a, b, _) => {
                    *a = self.point(*a);
                    *b = self.point(*b);
                }
                Element::Triangle(points, _) => *points = points.map(|p| self.point(p)),
            }
        }
        out
    }
}
