use crate::SCanvas;
use slate_core::layout::FMargin;
use slate_core::{FSlateDrawElement, FText, Rect, app_style::FAppStyle, font::FSlateFontInfo};

pub struct SPopupErrorText;

impl SPopupErrorText {
    /// Draw the inline indicator and its message below the anchor, flipping at window edges.
    pub fn paint<A: Copy>(ui: &mut SCanvas<A>, anchor: Rect, message: &str) {
        let symbol = FText::localized("UnrealEd", "Error", "!");
        let window = ui.draw.bounds;
        let saved = ui.draw.clip;
        ui.draw.set_clip(window);
        let font = FSlateFontInfo::NORMAL;
        let padding = FMargin::symmetric(3, 0);
        let measure = |text: &str| {
            let (width, height, _) = ui.transform.measure(text, font).unwrap_or_else(|| {
                (
                    text.chars().count() as i32 * i32::from(font.points),
                    anchor.height(),
                    0,
                )
            });
            (
                (width + padding.left + padding.right).min(window.width()),
                height.min(window.height()),
            )
        };
        let (w, h) = measure(symbol);
        let (width, height) = measure(message);
        let x = (anchor.max.x - w).max(anchor.min.x);
        let y = anchor.min.y + (anchor.height() - h) / 2;
        let left = x.min(window.max.x - width).max(window.min.x);
        let top = if y + h + height > window.max.y {
            (y - height).max(window.min.y)
        } else {
            y + h
        };
        for (bounds, text) in [
            (Rect::new(x, y, x + w, y + h), symbol),
            (Rect::new(left, top, left + width, top + height), message),
        ] {
            // Starship uses linear red 0.35 for the error background.
            let tint = 0xa00000;
            if let Some(brush) = FAppStyle::brush("ErrorReporting.Box") {
                ui.draw
                    .elements
                    .push((window, FSlateDrawElement::Brush(bounds, brush, tint)));
                if std::env::var_os("UE_ENGINE_DIR").is_none_or(|s| s.is_empty()) {
                    ui.draw.rounded(bounds, tint, 2);
                }
            }
            ui.label(padding.inset(bounds), text, font, 0xffffff);
        }
        ui.draw.set_clip(saved);
    }
}
