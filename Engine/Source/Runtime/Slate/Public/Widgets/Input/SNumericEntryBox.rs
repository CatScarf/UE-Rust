use crate::{SCanvas, SSpinBox};
use slate_core::{
    FSlateDrawElement, Rect, app_style::FAppStyle, font::FSlateFontInfo, style::FStyleColors,
};
use ue_core::color::FLinearColor;

pub struct SNumericEntryBox<'a, A> {
    pub action: Option<A>,
    pub edit: Option<&'a SSpinBox>,
    pub axis: Option<usize>,
}

impl<A: Copy> SNumericEntryBox<'_, A> {
    const LABELS: [FLinearColor; 3] = [
        FLinearColor([0.594, 0.0197, 0., 1.]),
        FLinearColor([0.1349, 0.3959, 0., 1.]),
        FLinearColor([0.0251, 0.207, 0.85, 1.]),
    ];

    /// Draw the narrow axis label in the native linear color space.
    fn decorator(ui: &mut SCanvas<A>, cell: Rect, axis: usize) {
        let Some(color) = Self::LABELS.get(axis) else {
            return;
        };
        let Some(brush) = FAppStyle::brush("NumericEntrySpinBox.NarrowDecorator") else {
            return;
        };
        let extent = brush.size.min(cell.height());
        let y = cell.min.y + (cell.height() - extent) / 2;
        let label = Rect::new(cell.min.x, y, cell.min.x + 2, y + extent);
        ui.draw.elements.push((
            ui.draw.clip,
            FSlateDrawElement::Brush(label, brush, u32::from_le_bytes(color.to_bgra())),
        ));
    }

    /// Keep input, clipping, axis labels and numeric values attached to one arranged cell.
    pub fn paint(&self, ui: &mut SCanvas<A>, cell: Rect, value: &str) {
        let saved = ui.draw.clip;
        let mut clip = cell;
        clip.clip(saved);
        if clip.width() <= 0 || clip.height() <= 0 {
            return;
        }
        ui.draw.set_clip(clip);
        if let Some(action) = self.action {
            ui.hit(cell, action);
        }
        let text = SSpinBox::frame(ui, cell, self.edit.is_some(), self.action.is_some());
        if let Some(axis) = self.axis {
            Self::decorator(ui, cell, axis);
        }
        if let (Some(edit), Some(action)) = (self.edit, self.action) {
            edit.paint(ui, text, action);
        } else {
            let fg = if self.action.is_some() {
                0xffffff
            } else {
                FStyleColors::FOREGROUND
            };
            ui.label(text, value, FSlateFontInfo::SMALL, fg);
        }
        ui.draw.set_clip(saved);
    }
}
