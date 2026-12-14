use crate::SCanvas;
use slate_core::{
    FSlateDrawElement, Rect, app_style::FAppStyle, layout::Slot, style::FStyleColors,
};

pub struct SExpanderArrow {
    pub depth: i32,
    pub indent: i32,
}

impl SExpanderArrow {
    /// Reserve the same arrow width for both branches and leaves.
    pub fn slot(&self) -> Slot {
        let size = FAppStyle::brush("TreeArrow_Collapsed").map_or(0, |brush| brush.size);
        let mut slot = Slot::auto(size, size);
        slot.padding.left = self.depth.max(0).saturating_mul(self.indent);
        slot
    }

    /// Hit only the button content and combine its style brush with subdued row foreground.
    pub fn paint<A: Copy>(
        ui: &mut SCanvas<A>,
        cell: Rect,
        expanded: bool,
        selected: bool,
        action: A,
        label: &str,
    ) {
        let key = match (expanded, cell.contains(ui.pointer)) {
            (true, true) => "TreeArrow_Expanded_Hovered",
            (true, false) => "TreeArrow_Expanded",
            (false, true) => "TreeArrow_Collapsed_Hovered",
            (false, false) => "TreeArrow_Collapsed",
        };
        if let Some(mut brush) = FAppStyle::brush(key) {
            ui.hit(cell, action);
            let mut image = Slot::auto(brush.size, brush.size);
            image.horizontal = slate_core::layout::Align::Center;
            image.vertical = slate_core::layout::Align::Center;
            let rect = image.arrange(cell);
            brush.tint[3] = (f32::from(brush.tint[3]) * 0.6).round() as u8;
            let tint = if selected {
                0xffffff
            } else {
                FStyleColors::FOREGROUND
            };
            let tint = ui.captioned_highlight(cell, crate::Icon::TreeArrow(expanded), tint, label);
            ui.draw
                .elements
                .push((ui.draw.clip, FSlateDrawElement::Brush(rect, brush, tint)));
        }
    }
}
