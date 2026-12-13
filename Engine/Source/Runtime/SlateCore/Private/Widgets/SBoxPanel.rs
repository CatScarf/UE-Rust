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

    /// Divide free space cumulatively so adjacent fractional boundaries round together.
    pub fn on_arrange_children(bounds: Rect, slots: &[Slot]) -> Vec<Rect> {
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
