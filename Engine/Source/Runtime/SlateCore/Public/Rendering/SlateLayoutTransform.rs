use crate::{FSlateDrawElement as Element, FSlateWindowElementList, Point, Rect};

#[derive(Clone, Copy)]
pub struct FSlateLayoutTransform {
    dpi: u32,
    stack: Option<StackOrigin>,
}

#[derive(Clone, Copy)]
struct StackOrigin {
    first: i32,
    end: i32,
    remainder: f32,
}

impl FSlateLayoutTransform {
    pub const IDENTITY: Self = Self {
        dpi: 96,
        stack: None,
    };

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

    /// Preserve exact advances when several auto-width slots share a row.
    pub fn text_width(self, text: &str, mut info: crate::font::FSlateFontInfo) -> Option<f32> {
        info.dpi = self.dpi;
        Some(crate::font::FSlateFontRenderer::measure(text, info)?.0 as f32 * self.scale().recip())
    }

    /// Anchor a measured glyph run to a trailing edge in screen space before returning its local origin.
    pub fn right_aligned_text(
        self,
        bounds: Rect,
        text: &str,
        mut info: crate::font::FSlateFontInfo,
    ) -> f32 {
        info.dpi = self.dpi;
        let Some((advance, _, _)) = crate::font::FSlateFontRenderer::measure(text, info) else {
            return 0.;
        };
        let available = self.pixel(bounds.max.x) - advance;
        (available as f32 - bounds.min.x as f32 * self.scale()).max(0.) / self.scale()
    }

    /// Use the unrounded line height to arrange text beside stretchable images.
    pub fn line_height(self, mut info: crate::font::FSlateFontInfo) -> Option<f32> {
        info.dpi = self.dpi;
        Some(crate::font::FSlateFontRenderer::measure("", info)?.1 as f32 * self.scale().recip())
    }

    /// Resolve an editable first-line baseline directly from the scaled font metrics.
    pub fn first_baseline(self, top: i32, mut info: crate::font::FSlateFontInfo) -> Option<f32> {
        info.dpi = self.dpi;
        let (_, _, baseline) = crate::font::FSlateFontRenderer::measure("", info)?;
        Some(top as f32 + baseline as f32 * self.scale().recip())
    }

    /// Return the centered baseline before snapping the run to the pixel grid.
    pub fn centered_baseline(
        self,
        rect: Rect,
        mut info: crate::font::FSlateFontInfo,
    ) -> Option<f32> {
        info.dpi = self.dpi;
        let (_, height, baseline) = crate::font::FSlateFontRenderer::measure("", info)?;
        let center = rect.min.y as f32 + rect.height() as f32 * 0.5;
        Some(center + (baseline as f32 - height as f32 * 0.5) / self.scale())
    }

    /// Resolve the overflow budget from both snapped ends of the label slot.
    pub fn middle_ellipsis(
        self,
        bounds: Rect,
        text: &str,
        mut info: crate::font::FSlateFontInfo,
    ) -> Option<String> {
        info.dpi = self.dpi;
        crate::font::FSlateFontRenderer::middle_ellipsis(text, info, self.rect(bounds).width())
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
        Ok(Self { dpi, stack: None })
    }

    /// Preserve fractional auto-height through the following rows up to the fixed trailing edge.
    pub fn after_auto_height(mut self, row: Rect, desired: f32, end: i32) -> Self {
        self.stack = None;
        let remainder = desired - row.height() as f32;
        if remainder.abs() <= 0.5 && remainder != 0. && row.max.y < end {
            self.stack = Some(StackOrigin {
                first: row.max.y,
                end,
                remainder,
            });
        }
        self
    }

    /// Snap accumulated row boundaries only after scaling to physical pixels.
    fn vertical_pixel(self, n: i32) -> i32 {
        if let Some(stack) = self.stack
            && (stack.first..stack.end).contains(&n)
        {
            let local = n as f32 + stack.remainder;
            return (local * self.scale() + 0.5).floor() as i32;
        }
        self.pixel(n)
    }

    /// Convert a physical event to its logical pixel, assigning half-way ties to the leading edge.
    pub fn local(self, p: Point) -> Point {
        let unit = |n: i32| ((i64::from(n) * 96 + 47).div_euclid(i64::from(self.dpi))) as i32;
        let mut y = unit(p.y);
        if self.stack.is_some() {
            if self.vertical_pixel(y) > p.y {
                y = y.saturating_sub(1);
            } else if self.vertical_pixel(y.saturating_add(1)) <= p.y {
                y = y.saturating_add(1);
            }
        }
        Point { x: unit(p.x), y }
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

    /// Keep the fractional translation independent of the desktop coordinate's magnitude.
    fn snap_horizontal(self, x: i32, local: f32) -> i32 {
        let absolute = f64::from(x) + f64::from(local);
        (absolute * f64::from(self.dpi) / 96. + 0.5).floor() as i32
    }

    /// Transform a local position to its physical edge.
    fn point(self, p: Point) -> Point {
        Point {
            x: self.pixel(p.x),
            y: self.vertical_pixel(p.y),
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
        let translations = std::mem::take(&mut list.translations);
        let mut slot_clips = std::mem::take(&mut list.slot_clips).into_iter().peekable();
        let clips = std::mem::take(&mut list.clip_bottoms);
        if self.dpi == 96 && self.stack.is_none() && translations.is_empty() && clips.is_empty() {
            return out;
        }
        let size = |v: u16| self.pixel(i32::from(v)).clamp(0, u16::MAX as i32) as u16;
        let mut clips = clips.into_iter().peekable();
        let mut translations = translations.into_iter().peekable();
        for (index, (clip, element)) in out.elements.iter_mut().enumerate() {
            let offset = translations
                .next_if(|(i, _)| *i == index)
                .map_or([0.; 4], |(_, v)| v);
            let project = |p: Point, dx: f32, dy: f32| {
                if dx == 0. && dy == 0. {
                    return self.point(p);
                }
                let extra = self
                    .stack
                    .filter(|s| (s.first..s.end).contains(&p.y))
                    .map_or(0., |s| s.remainder);
                Point {
                    x: self.snap_horizontal(p.x, dx),
                    y: ((p.y as f32 + dy + extra) * self.scale() + 0.5).floor() as i32,
                }
            };
            let point = |p| project(p, offset[0], offset[1]);
            let rect = |r: Rect| Rect {
                min: point(r.min),
                max: project(r.max, offset[0] + offset[2], offset[1] + offset[3]),
            };
            let bottom = clips
                .next_if(|(i, _)| *i == index)
                .map(|(_, delta)| project(clip.max, 0., delta).y);
            *clip = self.rect(*clip);
            if let Some((_, (slot, parent))) = slot_clips.next_if(|(i, _)| *i == index) {
                // Baseline alignment does not translate the vertical boundaries of the text slot.
                let inherited = self.rect(parent);
                clip.min.x = project(slot.min, offset[0], 0.).x.max(inherited.min.x);
                clip.max.x = project(slot.max, offset[0] + offset[2], 0.)
                    .x
                    .min(inherited.max.x)
                    .max(clip.min.x);
            }
            if let Some(y) = bottom {
                clip.max.y = y.max(clip.min.y);
            }
            clip.clip(out.bounds);
            match element {
                Element::Viewport(r)
                | Element::Gradient(r, _)
                | Element::Sprite(r, ..)
                | Element::Image(r, ..)
                | Element::Box(r, _) => *r = rect(*r),
                Element::Brush(r, brush, _) => {
                    let outer = rect(*r);
                    if brush.box_margin != [0; 4] {
                        let [l, t, right, b] = brush.box_margin.map(i32::from);
                        let inner = rect(Rect::new(
                            r.min.x + l,
                            r.min.y + t,
                            r.max.x - right,
                            r.max.y - b,
                        ));
                        brush.raster_margin = Some(
                            [
                                inner.min.x - outer.min.x,
                                inner.min.y - outer.min.y,
                                outer.max.x - inner.max.x,
                                outer.max.y - inner.max.y,
                            ]
                            .map(|n| n.clamp(0, i32::from(u16::MAX)) as u16),
                        );
                    }
                    *r = outer;
                }
                Element::OutlinedBox(r, _, _, radius, thickness) => {
                    *r = rect(*r);
                    *radius *= self.scale();
                    *thickness *= self.scale();
                }
                Element::RoundedBox(r, _, radius, _, size) => {
                    *size = [
                        (r.width() as f32 + offset[2]) * self.scale(),
                        (r.height() as f32 + offset[3]) * self.scale(),
                    ];
                    *r = rect(*r);
                    *radius *= self.scale();
                }
                Element::Font(p, _, info, _) => {
                    *p = point(*p);
                    info.dpi = self.dpi;
                }
                Element::Text(p, _, height, _) => {
                    *p = point(*p);
                    *height = size(*height);
                }
                Element::Line(a, b, _) => {
                    *a = point(*a);
                    *b = point(*b);
                }
                Element::Triangle(points, _) => *points = points.map(point),
            }
        }
        out
    }
}
