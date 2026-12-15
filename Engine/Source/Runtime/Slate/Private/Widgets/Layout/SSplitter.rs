use crate::{ACCENT, BACKGROUND, SCanvas};
use slate_core::{Point, Rect};

#[derive(Clone, Copy, PartialEq)]
pub enum EOrientation {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy)]
pub struct SSplitter {
    pub axis: EOrientation,
    pub handle: Rect,
    pub first: Rect,
    pub second: Rect,
}

pub struct SSplitter2x2 {
    pub panes: [Rect; 4],
    pub handles: [Rect; 2],
}

impl SSplitter2x2 {
    /// Allocate two matching rows per column with a shared handle intersection.
    pub fn arrange(area: Rect, ratio: [f32; 2]) -> Self {
        let split = |axis, length, share: f32| {
            SSplitter::arrange(
                area,
                axis,
                (SSplitter::child_space(length) as f32 * share).round() as i32,
                [20; 2],
            )
        };
        let x = split(EOrientation::Horizontal, area.width(), ratio[0]);
        let y = split(EOrientation::Vertical, area.height(), ratio[1]);
        let panes = std::array::from_fn(|i| {
            let col = if i < 2 { x.first } else { x.second };
            let row = if i % 2 == 0 { y.first } else { y.second };
            Rect::new(col.min.x, row.min.y, col.max.x, row.max.y)
        });
        Self {
            panes,
            handles: [x.handle, y.handle],
        }
    }
}

impl SSplitter {
    pub const HANDLE_SIZE: i32 = 5;
    pub const MINIMUM_SLOT_HEIGHT: i32 = 20;

    /// Honor the splitter drag minimum separately from passive layout and restoration.
    pub fn resize_share(span: i32, proposed: i32) -> Option<f32> {
        if span < 2 {
            return None;
        }
        let minimum = Self::MINIMUM_SLOT_HEIGHT.min(span / 2);
        Some(proposed.clamp(minimum, span - minimum) as f32 / span as f32)
    }

    /// Remove the physical handle before distributing space to resizable children.
    pub fn child_space(length: i32) -> i32 {
        (length - Self::HANDLE_SIZE).max(0)
    }
    /// Keep the adjacent divider fixed when dragging against a child's minimum size.
    pub fn resize_three(length: i32, edges: [f32; 2], handle: usize, delta: i32) -> [f32; 2] {
        let space = Self::child_space(Self::child_space(length));
        if space == 0 || delta == 0 {
            return edges;
        }
        let min = 20.min(space / 3);
        let mut cuts = Self::cuts(space, edges);
        if handle == 0 {
            cuts[0] = cuts[0].saturating_add(delta).clamp(min, cuts[1] - min);
        } else {
            cuts[1] = cuts[1]
                .saturating_add(delta)
                .clamp(cuts[0] + min, space - min);
        }
        cuts.map(|x| x as f32 / space as f32)
    }

    /// Snap both cumulative boundaries once for layout and drag calculations.
    fn cuts(space: i32, edges: [f32; 2]) -> [i32; 2] {
        let min = 20.min(space / 3);
        let first = ((edges[0] * space as f32).round() as i32).clamp(min, space - 2 * min);
        let last = ((edges[1] * space as f32).round() as i32).clamp(first + min, space - min);
        [first, last]
    }

    /// Resolve three fixed-position slots from their two cumulative boundaries.
    pub fn arrange_three(
        area: Rect,
        axis: EOrientation,
        edges: [f32; 2],
    ) -> ([Rect; 3], [Rect; 2]) {
        let length = if axis == EOrientation::Horizontal {
            area.width()
        } else {
            area.height()
        };
        let space = Self::child_space(Self::child_space(length));
        let [first, last] = Self::cuts(space, edges);
        let a = Self::arrange(area, axis, first, [0, 0]);
        let b = Self::arrange(a.second, axis, last - first, [0, 0]);
        ([a.first, b.first, b.second], [a.handle, b.handle])
    }

    /// Divide a parent along its local axis, keeping both child extents non-negative.
    pub fn arrange(r: Rect, axis: EOrientation, preferred: i32, min: [i32; 2]) -> Self {
        Self::arrange_with_handle(r, axis, preferred, min, Self::HANDLE_SIZE)
    }

    /// Use a style-specific physical handle independent of its hit target.
    pub(super) fn arrange_with_handle(
        r: Rect,
        axis: EOrientation,
        preferred: i32,
        min: [i32; 2],
        size: i32,
    ) -> Self {
        let horizontal = axis == EOrientation::Horizontal;
        let length = if horizontal { r.width() } else { r.height() }.max(0);
        let room = (length - size).max(0);
        let cut = if room < min[0] + min[1] {
            room * min[0] / (min[0] + min[1]).max(1)
        } else {
            preferred.clamp(min[0], room - min[1])
        };
        let mut first = r;
        let mut second = r;
        let mut handle = r;
        if horizontal {
            first.max.x = r.min.x + cut;
            second.min.x = (first.max.x + size).min(r.max.x);
            handle.min.x = first.max.x;
            handle.max.x = second.min.x;
        } else {
            first.max.y = r.min.y + cut;
            second.min.y = (first.max.y + size).min(r.max.y);
            handle.min.y = first.max.y;
            handle.max.y = second.min.y;
        }
        Self {
            axis,
            handle,
            first,
            second,
        }
    }

    /// Measure movement along the resize axis.
    pub fn offset(&self, p: Point) -> i32 {
        if self.axis == EOrientation::Horizontal {
            p.x - self.handle.min.x
        } else {
            p.y - self.handle.min.y
        }
    }

    /// Use the same docking handle for hit testing and painting.
    pub fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, action: A, active: bool) {
        let hit = self.handle;
        ui.hit(hit, action);
        ui.draw.fill(
            self.handle,
            if active || hit.contains(ui.pointer) {
                ACCENT
            } else {
                BACKGROUND
            },
        );
    }
}
