use slate::{FG, HEADER, MUTED, PANEL, SCanvas};
use slate_core::{FText, Rect, font::FSlateFontInfo, layout::FMargin};

#[derive(Default)]
pub struct SFilterSearchBox {
    pub input: slate::SSearchBox,
    recent: Vec<String>,
    pub open: bool,
}

impl SFilterSearchBox {
    /// Remember a committed nonempty expression once at the front of the list.
    pub fn commit(&mut self) {
        let text = self.input.text();
        if !text.is_empty() {
            self.recent.retain(|s| s != text);
            self.recent.insert(0, text.to_owned());
            self.recent.truncate(5);
        }
    }

    /// Restore the query without committing the menu choice as a new search.
    pub fn recall(&mut self, index: usize) {
        if let Some(value) = self.recent.get(index) {
            self.input.set_text(value);
        }
        self.open = false;
    }

    /// Attach a mouse-only single selection list to the right edge of the filter field.
    pub fn paint_history<A: Copy + PartialEq>(
        &self,
        ui: &mut SCanvas<A>,
        focus: A,
        dismiss: A,
        select: fn(usize) -> A,
    ) {
        if !self.open {
            return;
        }
        let Some(field) = ui.anchor(focus) else {
            return;
        };
        let empty = FText::localized(
            "CustomTextFilter",
            "EmptySearchHistoryText",
            "The Search History is Empty",
        );
        let font = FSlateFontInfo::NORMAL;
        let label = |i: usize| self.recent.get(i).map_or(empty, String::as_str);
        let count = self.recent.len().max(1);
        let mut width = field.width();
        let mut height = field.height();
        for i in 0..count {
            if let Some((w, h, _)) = ui.transform.measure(label(i), font) {
                width = width.max(w.min(500) + 4);
                height = height.max(h);
            }
        }
        let bounds = ui.draw.bounds;
        let x = (field.max.x - width).max(bounds.min.x);
        let total = height * count as i32 + 4;
        let y = if field.max.y + total <= bounds.max.y {
            field.max.y
        } else {
            (field.min.y - total).max(bounds.min.y)
        };
        let popup = Rect::new(
            x,
            y,
            (x + width).min(bounds.max.x),
            (y + total).min(bounds.max.y),
        );
        let saved = ui.draw.clip;
        ui.draw.set_clip(popup);
        ui.draw.fill(popup, PANEL);
        ui.hit(popup, dismiss);
        let content = FMargin::symmetric(2, 2).inset(popup);
        for i in 0..count {
            let top = content.min.y + i as i32 * height;
            let mut row = Rect::new(content.min.x, top, content.max.x, top + height);
            row.clip(content);
            let text = label(i);
            if self.recent.is_empty() {
                if let Some((w, _, _)) = ui.transform.measure(text, font) {
                    row.min.x += ((row.width() - w) / 2).max(0);
                }
                ui.label(row, text, font, MUTED);
            } else {
                ui.hit(row, select(i));
                if row.contains(ui.pointer) {
                    ui.draw.fill(row, HEADER);
                }
                ui.label(row, text, font, FG);
            }
        }
        ui.draw.set_clip(saved);
    }
}
