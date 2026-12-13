use super::{EOrientation, RECESSED, SCanvas, SSplitter};
use slate_core::Rect;

pub struct SHeaderRow {
    pub columns: SSplitter,
}

impl SHeaderRow {
    const HANDLE: i32 = 1;

    /// Allocate two fill columns after the fixed slots and scrollbar have taken their space.
    pub fn arrange(area: Rect, share: f32) -> Self {
        let width = (area.width() - Self::HANDLE).max(0);
        let preferred = (width as f32 * share).round() as i32;
        Self {
            columns: SSplitter::arrange_with_handle(
                area,
                EOrientation::Horizontal,
                preferred,
                [0, 0],
                Self::HANDLE,
            ),
        }
    }

    /// Apply the splitter minimum only during interactive resizing.
    pub fn resize([left, right]: [i32; 2], delta: i32, original: f32) -> f32 {
        let span = left + right;
        if span <= 40 || delta == 0 {
            return original;
        }
        left.saturating_add(delta).clamp(20, span - 20) as f32 / span as f32
    }

    /// Extend the grip over adjacent headers without widening the visible separator.
    pub fn paint_handle<A: Copy>(&self, ui: &mut SCanvas<A>, resize: fn([i32; 2]) -> A) {
        let split = &self.columns;
        let mut grip = split.handle;
        grip.min.x = (grip.min.x - 2).max(split.first.min.x);
        grip.max.x = (grip.max.x + 2).min(split.second.max.x);
        ui.hit(grip, resize([split.first.width(), split.second.width()]));
        ui.draw.fill(split.handle, RECESSED);
    }
}
