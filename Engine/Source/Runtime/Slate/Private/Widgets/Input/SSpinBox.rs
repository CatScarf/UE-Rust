use crate::{SCanvas, SSearchBox};
use slate_core::{Rect, font::FSlateFontInfo, layout::FMargin, style::FStyleColors};

#[derive(Default)]
pub struct SSpinBox {
    reference: f64,
    distance: f32,
    threshold: f32,
    pub input: SSearchBox,
}

impl SSpinBox {
    /// Accumulate physical pointer travel using Slate's desktop drag sensitivity.
    pub fn begin(&mut self, dpi: u32) {
        self.distance = 0.;
        self.threshold = (dpi as f32 / 25.4).max(5.);
    }

    /// Keep pointer jitter below the drag threshold out of the numeric value.
    pub fn drag(&mut self, dx: i32, scale: f32) -> bool {
        let dragging = self.distance > self.threshold;
        if !dragging {
            self.distance += dx.unsigned_abs() as f32 * scale;
        }
        dragging
    }

    /// A release without a drag places the numeric value in text mode.
    pub fn clicked(&self) -> bool {
        self.distance < self.threshold
    }

    /// Start a fresh text transaction with the complete value selected.
    pub fn enter(&mut self, value: f64) {
        self.reference = value;
        self.input.set_text(&value.to_string());
        self.input.focused = true;
        self.input.select_all();
    }

    /// Select the undetermined label so typing replaces it without changing untouched axes.
    pub fn enter_mixed(&mut self, rotation: bool) {
        self.reference = 0.;
        let ns = if rotation {
            "SRotatorInputBox"
        } else {
            "SVectorInputBox"
        };
        self.input.set_text(slate_core::FText::localized(
            ns,
            "MultipleValues",
            "Multiple Values",
        ));
        self.input.focused = true;
        self.input.select_all();
    }

    /// Reject invalid and non-finite values before notifying a property editor.
    pub fn number(&self) -> Option<f64> {
        let raw = self.input.text().trim();
        let text = raw.strip_suffix("...").unwrap_or(raw).trim_end();
        ue_core::basic_math::FBasicMathExpressionEvaluator::evaluate(text, self.reference).ok()
    }

    /// Share the Starship spin border and text inset across hover, display and inline editing.
    pub fn frame<A: Copy>(ui: &mut SCanvas<A>, cell: Rect, active: bool, enabled: bool) -> Rect {
        let border = if active {
            FStyleColors::PRIMARY
        } else if enabled && cell.contains(ui.pointer) {
            FStyleColors::HOVER
        } else {
            FStyleColors::INPUT_OUTLINE
        };
        ui.draw.rounded(cell, border, 4);
        ui.draw
            .rounded(FMargin::symmetric(1, 1).inset(cell), FStyleColors::INPUT, 3);
        FMargin {
            left: 7,
            right: 7,
            top: 2,
            bottom: 3,
        }
        .inset(cell)
    }

    /// Clip the editable run and caret to the same text area as the static value.
    pub fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, text: Rect, action: A) {
        let saved = ui.draw.clip;
        let mut clip = text;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        self.input
            .paint_run(ui, text, FSlateFontInfo::SMALL, action);
        ui.draw.set_clip(saved);
    }
}
