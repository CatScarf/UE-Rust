use super::{EOrientation, RECESSED, SCanvas, SSplitter};
use slate_core::Rect;

pub struct SHeaderRow {
    pub columns: SSplitter,
    pub fill_remainders: [f32; 2],
}

impl SHeaderRow {
    const HANDLE: i32 = 1;
    pub const LABEL_HEIGHT: i32 = 24;
    pub const HORIZONTAL_SEPARATOR: i32 = 2;

    /// Table rows use fill widths directly without the header's physical splitter.
    pub fn cell_boundary(area: Rect, share: f32) -> f32 {
        area.min.x as f32 + area.width() as f32 * share.clamp(0., 1.)
    }

    /// Draw the Starship rule below the entire row, including the scrollbar track.
    pub fn separator<A: Copy>(ui: &mut SCanvas<A>, header: Rect) {
        ui.draw.fill(
            Rect::new(
                header.min.x,
                header.max.y,
                header.max.x,
                header.max.y + Self::HORIZONTAL_SEPARATOR,
            ),
            RECESSED,
        );
    }

    const DETECTION: i32 = Self::HANDLE + 4;
    pub const CONTENT_PADDING: f32 = (Self::DETECTION + 2) as f32 * 0.5;

    /// Allocate two fill columns after the fixed slots and scrollbar have taken their space.
    pub fn arrange(area: Rect, share: f32) -> Self {
        Self::arrange_fractional(area, share, 0.)
    }

    /// Round splitter origins while retaining each fill column's allotted width for painting.
    pub fn arrange_fractional(area: Rect, share: f32, remainder: f32) -> Self {
        let space = (area.width() - Self::HANDLE).max(0);
        let available = (space as f32 + remainder).max(0.);
        let first = available * share.clamp(0., 1.);
        let preferred = (first + Self::HANDLE as f32).round() as i32 - Self::HANDLE;
        let preferred = preferred.clamp(0, space);
        Self {
            fill_remainders: [
                first - preferred as f32,
                available - first - (space - preferred) as f32,
            ],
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
        grip.min.x = (grip.min.x - (Self::DETECTION - Self::HANDLE) / 2).max(split.first.min.x);
        grip.max.x = (grip.max.x + (Self::DETECTION - Self::HANDLE) / 2).min(split.second.max.x);
        ui.hit(grip, resize([split.first.width(), split.second.width()]));
        ui.draw.fill(split.handle, RECESSED);
    }
}
