use crate::{SCanvas, SSearchBox};
use slate_core::{Rect, font::FSlateFontInfo, layout::FMargin, style::FStyleColors};

#[derive(Default)]
pub struct SInlineEditableTextBlock {
    pub input: SSearchBox,
    pub selected: bool,
}

impl SInlineEditableTextBlock {
    /// Start inline editing with the previous display label selected.
    pub fn enter(&mut self, text: &str) {
        self.selected = false;
        self.input.set_text(text);
        self.input.focused = true;
        self.input.select_all();
    }

    /// Share the measured text origin between paint and pointer-based caret placement.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        bounds: Rect,
        text: &str,
        font: FSlateFontInfo,
        action: A,
    ) {
        let saved = ui.draw.clip;
        let mut clip = bounds;
        clip.clip(saved);
        if clip.width() <= 0 || clip.height() <= 0 {
            return;
        }
        ui.hit(clip, action);
        ui.draw.set_clip(clip);
        if self.input.focused {
            ui.draw.rounded(bounds, FStyleColors::PRIMARY, 3);
            ui.draw.rounded(
                FMargin::symmetric(1, 1).inset(bounds),
                FStyleColors::INPUT,
                2,
            );
            let inner = FMargin::symmetric(4, 1).inset(bounds);
            clip.clip(inner);
            ui.draw.set_clip(clip);
            self.input.paint_run(ui, inner, font, action);
        } else {
            if self.selected {
                ui.draw.rounded(bounds, FStyleColors::SELECT, 3);
            }
            ui.label(bounds, text, font, 0xffffff);
        }
        ui.draw.set_clip(saved);
    }
}
