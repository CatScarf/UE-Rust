use crate::{Point, Rect};

#[derive(Clone, Copy, Default)]
pub struct FMargin {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl FMargin {
    /// Apply equal padding to the opposing edges of each axis.
    pub const fn symmetric(x: i32, y: i32) -> Self {
        Self {
            left: x,
            right: x,
            top: y,
            bottom: y,
        }
    }

    /// Reserve the child area inside the border.
    pub fn inset(self, r: Rect) -> Rect {
        let x = r.min.x + self.left;
        let y = r.min.y + self.top;
        Rect::new(
            x,
            y,
            (r.max.x - self.right).max(x),
            (r.max.y - self.bottom).max(y),
        )
    }
}

#[derive(Default, Clone, Copy)]
pub enum Align {
    #[default]
    Fill,
    Start,
    Center,
    End,
}

impl Align {
    /// Align against the complete allotment before applying asymmetric slot margins.
    fn span(self, start: i32, extent: i32, wanted: i32, before: i32, after: i32) -> (i32, i32) {
        let available = (extent - before - after).max(0);
        let size = wanted.clamp(0, available);
        let offset = match self {
            Self::Fill => return (start + before, start + before + available),
            Self::Start => before,
            Self::Center => (extent - size).div_euclid(2) + before - after,
            Self::End => extent - size - after,
        };
        (start + offset, start + offset + size)
    }
}

#[derive(Clone, Copy)]
pub struct Slot {
    pub desired: Point,
    pub padding: FMargin,
    pub stretch: u32,
    content: Option<(f32, f32)>,
    minimum: i32,
    maximum: i32,
    pub horizontal: Align,
    pub vertical: Align,
}

impl Slot {
    /// Reserve the natural size of a child before sharing excess space.
    pub fn auto(width: i32, height: i32) -> Self {
        Self {
            desired: Point {
                x: width,
                y: height,
            },
            padding: FMargin::default(),
            stretch: 0,
            content: None,
            minimum: 0,
            maximum: i32::MAX,
            horizontal: Align::Fill,
            vertical: Align::Fill,
        }
    }

    /// Allocate a proportional share of the remaining space.
    pub fn fill(weight: u32) -> Self {
        Self {
            stretch: weight,
            ..Self::auto(0, 0)
        }
    }

    /// Use desired size as the basis for independently weighted growth and shrinkage.
    pub fn fill_content(width: i32, height: i32, grow: f32, shrink: f32) -> Self {
        Self {
            content: Some((grow.max(0.), shrink.max(0.))),
            ..Self::auto(width, height)
        }
    }

    /// Constrain the content size along the stack axis before padding.
    pub fn constrained(mut self, min: i32, max: i32) -> Self {
        self.minimum = min.max(0);
        self.maximum = max.max(self.minimum);
        self
    }

    /// Include padding in the child's contribution to desired size.
    pub fn compute_desired_size(self) -> Point {
        Point {
            x: self.desired.x + self.padding.left + self.padding.right,
            y: self.desired.y + self.padding.top + self.padding.bottom,
        }
    }

    /// Center a child after adding fractional button padding to its desired height.
    pub fn centered_height(mut self, bounds: Rect, padding: f32) -> (Self, [f32; 2]) {
        let available = self.padding.inset(bounds).height().max(0) as f32;
        let height = (self.desired.y as f32 + padding).clamp(0., available);
        self.vertical = Align::Center;
        self.desired.y = height.round() as i32;
        let cell = self.arrange(bounds);
        let top = (bounds.height() as f32 - height) * 0.5
            + (bounds.min.y + self.padding.top - self.padding.bottom - cell.min.y) as f32;
        (self, [top, top + height - cell.height() as f32])
    }

    /// Preserve half-unit vertical centering until the draw transform snaps to device pixels.
    pub fn vertical_remainder(self, bounds: Rect) -> f32 {
        if matches!(self.vertical, Align::Center) {
            let size = self.desired.y.clamp(0, self.padding.inset(bounds).height());
            (bounds.height() - size).rem_euclid(2) as f32 * 0.5
        } else {
            0.
        }
    }

    /// Place content within a padded slot using independent alignment rules.
    pub fn arrange(self, bounds: Rect) -> Rect {
        let p = self.padding;
        let (x, u) = self.horizontal.span(
            bounds.min.x,
            bounds.width(),
            self.desired.x,
            p.left,
            p.right,
        );
        let (y, v) = self.vertical.span(
            bounds.min.y,
            bounds.height(),
            self.desired.y,
            p.top,
            p.bottom,
        );
        Rect::new(x, y, u, v)
    }
}

#[derive(Default)]
struct FlexItem {
    size: f32,
    pad: f32,
    grow: f32,
    shrink: f32,
    minimum: f32,
    maximum: f32,
}

impl FlexItem {
    /// Redistribute unconsumed space when an item hits either of its limits.
    fn distribute(items: &mut [Self], mut free: f32, growing: bool) {
        let weight = |item: &Self| if growing { item.grow } else { item.shrink };
        for _ in 0..items.len().min(5) {
            let total = items.iter().map(weight).sum::<f32>();
            if total < 1e-4 || free.abs() < 1e-6 {
                break;
            }
            let mut consumed = 0.;
            for item in items.iter_mut().filter(|i| weight(i) > 0.) {
                let requested = item.size + free * (weight(item) / total);
                let next = requested.clamp(item.minimum, item.maximum);
                if requested <= item.minimum || requested >= item.maximum {
                    item.grow = 0.;
                    item.shrink = 0.;
                }
                consumed += next - item.size;
                item.size = next;
            }
            free -= consumed;
        }
    }
}

pub struct SBoxPanel<const HORIZONTAL: bool>;
pub type SHorizontalBox = SBoxPanel<true>;
pub type SVerticalBox = SBoxPanel<false>;

/// Keep both edges of an auto-width child available until the final DPI transform.
#[derive(Clone, Copy)]
pub struct FArrangedSlot {
    pub rect: Rect,
    pub leading: f32,
    pub trailing: f32,
}

impl SBoxPanel<true> {
    /// Accumulate measured float slots in the panel's double-precision desired size.
    pub fn desired_width(slots: &[Slot], fractions: &[f32]) -> f32 {
        slots
            .iter()
            .enumerate()
            .map(|(i, slot)| {
                let width = slot.desired.x as f32 + fractions.get(i).copied().unwrap_or_default();
                f64::from(
                    width.clamp(slot.minimum as f32, slot.maximum as f32)
                        + (slot.padding.left + slot.padding.right) as f32,
                )
            })
            .sum::<f64>() as f32
    }

    /// Distribute remaining width after measuring all auto slots at full precision.
    pub fn arrange_horizontal(
        bounds: Rect,
        slots: &[Slot],
        fractions: &[f32],
    ) -> Vec<FArrangedSlot> {
        Self::arrange_content(bounds, slots, fractions, 0.)
    }

    /// Allocate stretch slots from the splitter's unsnapped child width.
    pub fn arrange_width(
        bounds: Rect,
        slots: &[Slot],
        fractions: &[f32],
        remainder: f32,
    ) -> Vec<FArrangedSlot> {
        Self::arrange_content(bounds, slots, fractions, remainder)
    }
}

impl<const H: bool> SBoxPanel<H> {
    /// Sum along the stacking axis and retain the widest cross-axis child.
    pub fn compute_desired_size(slots: &[Slot]) -> Point {
        slots.iter().fold(Point { x: 0, y: 0 }, |size, s| {
            let d = s.compute_desired_size();
            if H {
                Point {
                    x: size.x + d.x,
                    y: size.y.max(d.y),
                }
            } else {
                Point {
                    x: size.x.max(d.x),
                    y: size.y + d.y,
                }
            }
        })
    }

    /// Resolve content-based flex sizing before rounding shared child boundaries.
    fn arrange_content(
        bounds: Rect,
        slots: &[Slot],
        fractions: &[f32],
        remainder: f32,
    ) -> Vec<FArrangedSlot> {
        let mut fixed = 0.;
        let total = (if H { bounds.width() } else { bounds.height() }) as f32 + remainder;
        let mut grow = 0.;
        let mut natural = 0.;
        let mut sizes = Vec::with_capacity(slots.len());
        for (index, s) in slots.iter().enumerate() {
            let basis = ((if H { s.desired.x } else { s.desired.y }) as f32
                + fractions.get(index).copied().unwrap_or_default())
            .clamp(s.minimum as f32, s.maximum as f32);
            let pad = if H {
                s.padding.left + s.padding.right
            } else {
                s.padding.top + s.padding.bottom
            } as f32;
            fixed += pad;
            let mut item = FlexItem {
                size: basis,
                pad,
                ..Default::default()
            };
            if let Some((g, k)) = s.content {
                item.grow = g;
                item.shrink = k * basis;
                item.minimum = s.minimum as f32;
                item.maximum = s.maximum as f32;
                item.size = basis.clamp(item.minimum, item.maximum);
                natural += item.size;
                grow += item.grow;
            } else if s.stretch > 0 {
                natural += basis;
                grow += s.stretch as f32;
            } else {
                fixed += basis;
            }
            sizes.push(item);
        }
        let available = (total - fixed).max(0.);
        let mut remaining = available;
        for (s, item) in slots.iter().zip(&mut sizes) {
            if s.stretch > 0 {
                item.size = available * s.stretch as f32 / grow;
            }
            if s.stretch > 0 || s.content.is_some() {
                remaining -= item.size;
            }
        }
        FlexItem::distribute(&mut sizes, remaining, available > natural);

        let mut position = 0_f32;
        slots
            .iter()
            .zip(sizes)
            .map(|(slot, item)| {
                let first = position.round() as i32;
                let leading = position - first as f32;
                position += item.size + item.pad;
                let end = position.round() as i32;
                let mut r = bounds;
                if H {
                    r.min.x += first;
                    r.max.x = bounds.min.x + end;
                } else {
                    r.min.y += first;
                    r.max.y = bounds.min.y + end;
                }
                FArrangedSlot {
                    rect: slot.arrange(r),
                    leading,
                    trailing: position - end as f32,
                }
            })
            .collect()
    }

    /// Divide free space cumulatively so adjacent fractional boundaries round together.
    pub fn on_arrange_children(bounds: Rect, slots: &[Slot]) -> Vec<Rect> {
        if slots.iter().any(|s| s.content.is_some()) {
            return Self::arrange_content(bounds, slots, &[], 0.)
                .into_iter()
                .map(|a| a.rect)
                .collect();
        }
        let extent = |s: &Slot| {
            let p = s.padding;
            let fixed = s.stretch == 0;
            if H {
                p.left + p.right + if fixed { s.desired.x } else { 0 }
            } else {
                p.top + p.bottom + if fixed { s.desired.y } else { 0 }
            }
        };
        let fixed: i32 = slots.iter().map(extent).sum();
        let weight = slots
            .iter()
            .map(|s| i64::from(s.stretch))
            .sum::<i64>()
            .max(1);
        let available = if H { bounds.width() } else { bounds.height() };
        let free = i64::from((available - fixed).max(0));
        let mut start = if H { bounds.min.x } else { bounds.min.y };
        let mut used = 0i64;
        let share = |n| ((free * n + weight / 2) / weight) as i32;
        slots
            .iter()
            .map(|slot| {
                let mut r = bounds;
                let before = share(used);
                used += i64::from(slot.stretch);
                let end = start + extent(slot) + share(used) - before;
                if H {
                    r.min.x = start;
                    r.max.x = end;
                } else {
                    r.min.y = start;
                    r.max.y = end;
                }
                start = end;
                slot.arrange(r)
            })
            .collect()
    }
}
