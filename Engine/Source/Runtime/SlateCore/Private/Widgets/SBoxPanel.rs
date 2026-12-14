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
    /// Align one desired extent within its allocated span.
    fn span(self, start: i32, available: i32, wanted: i32) -> (i32, i32) {
        let size = wanted.clamp(0, available);
        let extra = available - size;
        let offset = match self {
            Self::Fill => return (start, start + available),
            Self::Start => 0,
            Self::Center => extra / 2,
            Self::End => extra,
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

    /// Place content within a padded slot using independent alignment rules.
    pub fn arrange(self, bounds: Rect) -> Rect {
        let inner = self.padding.inset(bounds);
        let (x, u) = self
            .horizontal
            .span(inner.min.x, inner.width(), self.desired.x);
        let (y, v) = self
            .vertical
            .span(inner.min.y, inner.height(), self.desired.y);
        Rect::new(x, y, u, v)
    }
}

#[derive(Default)]
struct FlexItem {
    size: f64,
    pad: f64,
    grow: f64,
    shrink: f64,
    minimum: f64,
    maximum: f64,
}

impl FlexItem {
    /// Redistribute unconsumed space when an item hits either of its limits.
    fn distribute(items: &mut [Self], mut free: f64, growing: bool) {
        let weight = |item: &Self| if growing { item.grow } else { item.shrink };
        for _ in 0..items.len().min(5) {
            let total = items.iter().map(weight).sum::<f64>();
            if total < 1e-4 || free.abs() < 1e-6 {
                break;
            }
            let mut consumed = 0.;
            for item in items.iter_mut().filter(|i| weight(i) > 0.) {
                let requested = item.size + free * weight(item) / total;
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
    fn arrange_content(bounds: Rect, slots: &[Slot]) -> Vec<Rect> {
        let mut free = if H { bounds.width() } else { bounds.height() } as f64;
        let mut grow = 0.;
        let mut natural = 0.;
        let mut sizes = Vec::with_capacity(slots.len());
        for s in slots {
            let basis = if H { s.desired.x } else { s.desired.y }.max(0) as f64;
            let pad = if H {
                s.padding.left + s.padding.right
            } else {
                s.padding.top + s.padding.bottom
            } as f64;
            free -= pad;
            let mut item = FlexItem {
                size: basis,
                pad,
                ..Default::default()
            };
            if let Some((g, k)) = s.content {
                item.grow = f64::from(g);
                item.shrink = f64::from(k) * basis;
                item.minimum = f64::from(s.minimum);
                item.maximum = f64::from(s.maximum);
                item.size = basis.clamp(item.minimum, item.maximum);
                natural += item.size;
                grow += item.grow;
            } else if s.stretch > 0 {
                natural += basis;
                grow += f64::from(s.stretch);
            } else {
                free -= basis;
            }
            sizes.push(item);
        }
        let available = free.max(0.);
        let mut remaining = available;
        for (s, item) in slots.iter().zip(&mut sizes) {
            if s.stretch > 0 {
                item.size = available * f64::from(s.stretch) / grow;
            }
            if s.stretch > 0 || s.content.is_some() {
                remaining -= item.size;
            }
        }
        FlexItem::distribute(&mut sizes, remaining, available > natural);
        let mut position = 0_f64;
        slots
            .iter()
            .zip(sizes)
            .map(|(slot, item)| {
                let first = position.round() as i32;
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
                slot.arrange(r)
            })
            .collect()
    }

    /// Divide free space cumulatively so adjacent fractional boundaries round together.
    pub fn on_arrange_children(bounds: Rect, slots: &[Slot]) -> Vec<Rect> {
        if slots.iter().any(|s| s.content.is_some()) {
            return Self::arrange_content(bounds, slots);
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
