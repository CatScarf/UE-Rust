use crate::{ACCENT, FG, HEADER, MUTED, SCanvas};
use slate_core::Rect;

#[derive(Default)]
pub struct SSearchBox {
    value: String,
    cursor: usize,
    pub focused: bool,
}

impl SSearchBox {
    /// Return the unmodified search expression.
    pub fn text(&self) -> &str {
        &self.value
    }

    /// Clear the expression without changing keyboard focus.
    pub fn clear(&mut self) {
        self.value.clear();
        self.cursor = 0;
    }

    /// Insert a scalar at the current UTF-8 boundary.
    pub fn insert(&mut self, ch: char) -> bool {
        if ch.is_control() || !self.focused {
            return false;
        }
        self.value.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
        true
    }

    /// Handle navigation and erasure without splitting multi-byte text.
    pub fn key(&mut self, key: usize) -> bool {
        if !self.focused {
            return false;
        }
        let left = self.value[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        let right = self.cursor
            + self.value[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
        let old = self.value.len();
        match key {
            8 => {
                self.value.replace_range(left..self.cursor, "");
                self.cursor = left;
            }
            46 => self.value.replace_range(self.cursor..right, ""),
            35 => self.cursor = self.value.len(),
            36 => self.cursor = 0,
            37 => self.cursor = left,
            39 => self.cursor = right,
            27 if !self.value.is_empty() => self.clear(),
            13 | 27 => self.focused = false,
            _ => {}
        }
        self.value.len() != old
    }

    /// Draw a clipped single-line field with a clear control and insertion indicator.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        placeholder: &str,
        focus: A,
        clear: A,
    ) {
        let saved = ui.draw.clip;
        ui.hit(r, focus);
        let (x, y) = (r.min.x, r.min.y);
        ui.draw.rounded(
            r,
            if self.focused {
                ACCENT
            } else if r.contains(ui.pointer) {
                MUTED
            } else {
                HEADER
            },
            5,
        );
        ui.draw.rounded(
            Rect::new(x + 1, y + 1, r.max.x - 1, r.max.y - 1),
            slate_core::style::FStyleColors::INPUT,
            4,
        );
        ui.icon(x + 13, y + 12, crate::Icon::Search, MUTED);
        let mut clip = Rect::new(x + 24, y + 1, r.max.x - 24, r.max.y - 1);
        clip.clip(saved);
        ui.draw.set_clip(clip);
        if self.value.is_empty() && !self.focused {
            ui.draw.text(x + 26, y + 17, placeholder, 13, MUTED);
        } else {
            let mut display = self.value.clone();
            if self.focused {
                display.insert(self.cursor, '│');
                let capacity = (clip.width() / 10).max(1) as usize;
                let skip = self.value[..self.cursor]
                    .chars()
                    .count()
                    .saturating_sub(capacity.saturating_sub(1));
                display = display.chars().skip(skip).collect();
            }
            ui.draw.text(x + 26, y + 17, display, 14, FG);
        }
        ui.draw.set_clip(saved);
        if !self.value.is_empty() {
            ui.button(
                Rect::new(r.max.x - 24, y + 1, r.max.x - 1, r.max.y - 1),
                "×",
                clear,
                false,
            );
        }
    }
}
