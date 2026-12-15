use crate::SCanvas;
use slate_core::{Color, Point, Rect, layout::Slot};

pub struct SBorder {
    pub child: Slot,
    pub color: Color,
    pub radius: u16,
    pub desired_size_scale: [f32; 2],
}

impl SBorder {
    pub const DEFAULT_PADDING: slate_core::layout::FMargin =
        slate_core::layout::FMargin::symmetric(2, 2);

    /// Scale the padded child request without changing the paint transform.
    pub fn compute_desired_size(&self) -> Point {
        let child = self.child.compute_desired_size();
        Point {
            x: (child.x as f32 * self.desired_size_scale[0]).round() as i32,
            y: (child.y as f32 * self.desired_size_scale[1]).round() as i32,
        }
    }

    /// Paint the background before exposing the padded child geometry.
    pub fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, bounds: Rect) -> Rect {
        ui.draw.rounded(bounds, self.color, self.radius);
        self.child.arrange(bounds)
    }
}
