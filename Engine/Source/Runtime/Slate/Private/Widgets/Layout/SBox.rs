use slate_core::{Point, Rect, layout::Slot};

pub struct SBox {
    pub child: Slot,
    pub width_override: Option<i32>,
    pub height_override: Option<i32>,
}

impl SBox {
    /// Apply dimension overrides after measuring the padded child.
    pub fn compute_desired_size(&self) -> Point {
        let desired = self.child.compute_desired_size();
        Point {
            x: self.width_override.unwrap_or(desired.x).max(0),
            y: self.height_override.unwrap_or(desired.y).max(0),
        }
    }

    /// Arrange the child within the actual space granted by the parent.
    pub fn on_arrange_children(&self, bounds: Rect) -> Rect {
        self.child.arrange(bounds)
    }
}
