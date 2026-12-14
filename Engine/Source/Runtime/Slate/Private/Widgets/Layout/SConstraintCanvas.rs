use slate_core::Rect;

#[derive(Clone, Copy, Default)]
pub struct FAnchors {
    pub minimum: [f32; 2],
    pub maximum: [f32; 2],
}

#[derive(Clone, Copy)]
pub struct FAnchorData {
    pub offsets: [f32; 4],
    pub anchors: FAnchors,
    pub alignment: [f32; 2],
}

impl Default for FAnchorData {
    /// Initialize a new panel slot with the engine's default desired rectangle.
    fn default() -> Self {
        Self {
            offsets: [0., 0., 100., 30.],
            anchors: Default::default(),
            alignment: [0.; 2],
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct FSlot {
    pub layout: FAnchorData,
    pub auto_size: bool,
    pub z_order: i32,
}

pub struct SConstraintCanvas {
    pub bounds: Rect,
    pub scale: f32,
}

impl SConstraintCanvas {
    /// Resolve fixed and stretched dimensions independently in local Slate units.
    fn axis(&self, slot: &FSlot, desired: f32, axis: usize, extent: i32) -> [i32; 2] {
        let layout = slot.layout;
        let start = layout.anchors.minimum[axis];
        let end = layout.anchors.maximum[axis];
        let offset = layout.offsets[axis] * self.scale;
        let far = layout.offsets[axis + 2] * self.scale;
        let anchor = start * extent as f32 + offset;
        let (lower, upper) = if start == end {
            let size = if slot.auto_size { desired } else { far };
            let origin = anchor - layout.alignment[axis] * size;
            (origin, origin + size)
        } else {
            (anchor, end * extent as f32 - far)
        };
        [lower.round() as i32, upper.round() as i32]
    }

    /// Snap both physical edges after applying the pivot and viewport transform.
    pub fn arrange(&self, slot: &FSlot, desired: [f32; 2]) -> Rect {
        let [left, right] = self.axis(slot, desired[0], 0, self.bounds.width());
        let [top, bottom] = self.axis(slot, desired[1], 1, self.bounds.height());
        Rect {
            min: slate_core::Point {
                x: self.bounds.min.x.saturating_add(left),
                y: self.bounds.min.y.saturating_add(top),
            },
            max: slate_core::Point {
                x: self.bounds.min.x.saturating_add(right),
                y: self.bounds.min.y.saturating_add(bottom),
            },
        }
    }
}
