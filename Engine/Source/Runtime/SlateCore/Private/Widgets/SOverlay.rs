use crate::{Point, Rect, layout::Slot};

pub struct SOverlay;

impl SOverlay {
    /// Each layer contributes to the same extent rather than consuming sibling space.
    pub fn compute_desired_size(layers: &[Slot]) -> Point {
        layers
            .iter()
            .map(|layer| layer.compute_desired_size())
            .fold(Point::default(), |size, child| Point {
                x: size.x.max(child.x),
                y: size.y.max(child.y),
            })
    }

    /// Preserve layer order and apply alignment inside the shared geometry.
    pub fn on_arrange_children<const N: usize>(bounds: Rect, layers: [Slot; N]) -> [Rect; N] {
        layers.map(|layer| layer.arrange(bounds))
    }
}
