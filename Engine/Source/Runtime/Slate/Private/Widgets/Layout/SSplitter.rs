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

impl SSplitter {
    pub const HANDLE_SIZE: i32 = 5;

    /// Remove the physical handle before distributing space to resizable children.
    pub fn child_space(length: i32) -> i32 {
        (length - Self::HANDLE_SIZE).max(0)
    }
    /// Divide a parent along its local axis, keeping both child extents non-negative.
    pub fn arrange(r: Rect, axis: EOrientation, preferred: i32, min: [i32; 2]) -> Self {
        let horizontal = axis == EOrientation::Horizontal;
        let length = if horizontal { r.width() } else { r.height() }.max(0);
        let room = Self::child_space(length);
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
            second.min.x = (first.max.x + Self::HANDLE_SIZE).min(r.max.x);
            handle.min.x = first.max.x;
            handle.max.x = second.min.x;
        } else {
            first.max.y = r.min.y + cut;
            second.min.y = (first.max.y + Self::HANDLE_SIZE).min(r.max.y);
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
