#[path = "../Text/SlateEditableTextLayout.rs"]
mod editable;
use crate::{ACCENT, FG, SCanvas};
use slate_core::Rect;

#[derive(Default, Clone)]
pub struct SSearchBox {
    value: String,
    cursor: usize,
    scroll: std::cell::Cell<i32>,
    anchor: Option<usize>,
    history: editable::FSlateEditableTextLayout,
    pub focused: bool,
}

impl SSearchBox {
    /// Return the unmodified search expression.
    pub fn text(&self) -> &str {
        &self.value
    }

    /// Replace the full expression and position the cursor at the final UTF-8 boundary.
    pub fn set_text(&mut self, text: &str) {
        self.history = Default::default();
        self.scroll.set(0);
        text.clone_into(&mut self.value);
        self.cursor = text.len();
        self.anchor = None;
    }

    /// Clear the expression without changing keyboard focus.
    pub fn clear(&mut self) {
        self.history = Default::default();
        self.scroll.set(0);
        self.value.clear();
        self.anchor = None;
        self.cursor = 0;
    }

    /// Resolve a click against the scrolled text origin from the last painted frame.
    pub fn place_cursor<A: Copy + PartialEq>(
        &mut self,
        ui: &SCanvas<A>,
        focus: A,
        x: i32,
        extend: bool,
    ) {
        if let Some(&(_, origin, font)) = ui.edit_runs.iter().rev().find(|(a, ..)| *a == focus)
            && let Some(index) =
                ui.transform
                    .character_at_offset(&self.value, font, x.saturating_sub(origin))
        {
            self.begin_move(extend);
            self.cursor = index;
        }
    }

    /// Capture the initial cursor once when extending a range.
    fn begin_move(&mut self, extend: bool) {
        if extend {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
    }

    /// Select the full UTF-8 buffer with the caret at its end.
    pub fn select_all(&mut self) {
        if self.focused {
            self.anchor = Some(0);
            self.cursor = self.value.len();
        }
    }

    /// Release selection and local history when the current edit is committed.
    pub fn commit(&mut self) {
        self.history = Default::default();
        self.scroll.set(0);
        self.focused = false;
        self.anchor = None;
    }

    /// Restore a local edit without modifying the editor transaction stack.
    pub fn restore_edit(&mut self, redo: bool) -> bool {
        self.focused
            && self
                .history
                .restore(redo, &mut self.value, &mut self.cursor, &mut self.anchor)
    }

    /// Return the selected slice in source order regardless of drag direction.
    pub fn selected_text(&self) -> Option<&str> {
        let start = self.anchor?;
        (start != self.cursor).then(|| &self.value[start.min(self.cursor)..start.max(self.cursor)])
    }

    /// Insert a single-line clipboard payload as one undoable text transaction.
    pub fn paste(&mut self, text: &str) -> bool {
        if !self.focused {
            return false;
        }
        let value: String = text.chars().filter(|ch| !ch.is_control()).collect();
        if value.is_empty() {
            return false;
        }
        self.history.push(&self.value, self.cursor, self.anchor);
        self.delete_selection();
        self.value.insert_str(self.cursor, &value);
        self.cursor += value.len();
        true
    }

    /// Consume the selected bytes in either direction and leave the caret at their start.
    fn delete_selection(&mut self) -> bool {
        let Some(start) = self.anchor.take() else {
            return false;
        };
        let range = start.min(self.cursor)..start.max(self.cursor);
        self.cursor = range.start;
        let changed = !range.is_empty();
        self.value.replace_range(range, "");
        changed
    }

    /// Insert a scalar at the current UTF-8 boundary.
    pub fn insert(&mut self, ch: char) -> bool {
        if ch.is_control() || !self.focused {
            return false;
        }
        self.history.push(&self.value, self.cursor, self.anchor);
        self.delete_selection();
        self.value.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
        true
    }

    /// Handle navigation and erasure without splitting multi-byte text.
    pub fn key(&mut self, key: usize) -> bool {
        self.edit_key(key, false)
    }

    /// Extend the active range with Shift navigation or erase the selected text.
    pub fn edit_key(&mut self, key: usize, extend: bool) -> bool {
        if !self.focused {
            return false;
        }
        if matches!(key, 8 | 46) {
            let selected = self.anchor.is_some_and(|i| i != self.cursor);
            if !selected
                && ((key == 8 && self.cursor == 0)
                    || (key == 46 && self.cursor == self.value.len()))
            {
                return false;
            }
            self.history.push(&self.value, self.cursor, self.anchor);
            if self.delete_selection() {
                return true;
            }
        }
        if matches!(key, 35..=37 | 39) {
            self.begin_move(extend);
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
            13 | 27 => self.commit(),
            _ => {}
        }
        self.value.len() != old
    }

    /// Draw a filter with its search glyph and clear action.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        placeholder: &str,
        focus: A,
        clear: A,
    ) {
        self.paint_field(ui, r, placeholder, (focus, clear), true, None);
    }

    /// Include the filter bar's history button inside the editable field.
    pub fn paint_filter<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        placeholder: &str,
        actions: [A; 3],
    ) {
        let [focus, clear, history] = actions;
        self.paint_field(ui, r, placeholder, (focus, clear), true, Some(history));
    }

    /// Measure the editable text box with its style padding and optional search controls.
    pub fn desired_height(transform: slate_core::FSlateLayoutTransform, search: bool) -> i32 {
        use slate_core::font::FSlateFontInfo;
        let info = if search {
            FSlateFontInfo::NORMAL
        } else {
            FSlateFontInfo::LOG
        };
        let line = transform
            .measure("M", info)
            .map_or(i32::from(info.pixels()), |m| m.1);
        let content = line + 3 + 4;
        if search { content.max(16 + 2) } else { content }
    }

    /// Use the output log typeface and editable box padding for command input.
    pub fn paint_console<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        placeholder: &str,
        focus: A,
        clear: A,
    ) {
        self.paint_field(ui, r, placeholder, (focus, clear), false, None);
    }

    /// Clip the text and insertion caret to the editable portion of the control.
    fn paint_field<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        placeholder: &str,
        (focus, clear): (A, A),
        search: bool,
        history: Option<A>,
    ) {
        use slate_core::{font::FSlateFontInfo, layout::FMargin, style::FStyleColors};
        let saved = ui.draw.clip;
        let mut visible = r;
        visible.clip(saved);
        if visible.width() <= 0 || visible.height() <= 0 {
            return;
        }
        ui.hit(r, focus);
        let border = if self.focused {
            ACCENT
        } else if r.contains(ui.pointer) {
            FStyleColors::HOVER
        } else if search {
            FStyleColors::SECONDARY
        } else {
            FStyleColors::INPUT_OUTLINE
        };
        let radius = if search { r.height() as f32 * 0.5 } else { 4. };
        ui.draw
            .outlined_box(r, FStyleColors::INPUT, border, radius, 1.);
        ui.draw.set_clip(visible);
        let mut text = FMargin {
            left: 8,
            top: 3,
            right: if history.is_some() { 30 } else { 8 },
            bottom: 4,
        }
        .inset(r);
        let mid = r.min.y + r.height() / 2;
        let font = if search {
            let icon = if self.value.is_empty() {
                crate::Icon::Search
            } else {
                ui.hit(
                    Rect::new(r.min.x, r.min.y, (r.min.x + 18).min(r.max.x), r.max.y),
                    clear,
                );
                crate::Icon::ClearSearch
            };
            let image = 14;
            let mut glass = slate_core::layout::Slot::auto(image, image);
            glass.horizontal = slate_core::layout::Align::Center;
            glass.vertical = slate_core::layout::Align::Center;
            glass.padding.left = 4;
            let width = glass.compute_desired_size().x;
            let slot = Rect::new(r.min.x, r.min.y, r.min.x + width, r.max.y);
            let bounds = glass.arrange(slot);
            let tint = ui.icon_highlight(slot, icon, FG);
            let start = ui.draw.elements.len();
            ui.brush(
                bounds.min.x + image / 2,
                bounds.min.y + image / 2,
                icon,
                tint,
                Some(image),
            );
            ui.draw
                .position_elements(start, [0., glass.vertical_remainder(slot)]);
            text.min.x += width;
            FSlateFontInfo::NORMAL
        } else {
            if !self.value.is_empty() && r.width() > 48 {
                let clear_rect = Rect::new(r.max.x - 24, r.min.y + 1, r.max.x - 1, r.max.y - 1);
                ui.button(clear_rect, "×", clear, false);
                text.max.x = clear_rect.min.x;
            }
            FSlateFontInfo::LOG
        };
        if let Some(history) = history
            && r.width() > 48
        {
            let size =
                slate_core::app_style::FAppStyle::brush("Icons.ChevronDown").map_or(16, |b| b.size);
            let right = r.max.x - 4 - 2;
            let button = Rect::new(right - size, mid - size / 2, right, mid + size / 2);
            ui.hit(button, history);
            let tint = ui.icon_highlight(button, crate::Icon::Chevron, FG);
            let start = ui.draw.elements.len();
            ui.icon(right - size / 2, mid, crate::Icon::Chevron, tint);
            ui.draw
                .position_elements(start, [0., (r.height() % 2) as f32 * 0.5]);
        }
        if text.width() > 0 && text.height() > 0 {
            let mut clip = text;
            clip.clip(visible);
            ui.draw.set_clip(clip);
            let first = ui.draw.elements.len();
            let caret = Self::caret_width(font);
            let inset = caret.round() as i32;
            text = FMargin::symmetric(inset, 0).inset(text);
            if self.value.is_empty() && (!search || !self.focused || history.is_some()) {
                let color = FStyleColors::blend(FG, FStyleColors::INPUT, 0.35);
                if search {
                    ui.label(text, placeholder, font, color);
                } else {
                    ui.first_line(text, placeholder, font, color);
                }
            }
            if self.focused || !self.value.is_empty() {
                self.paint_scrolled(ui, text, font, focus, inset);
            }
            ui.draw.position_elements(first, [caret - inset as f32, 0.]);
        }
        ui.draw.set_clip(saved);
    }

    /// Reserve the unscaled font's caret advance on both sides of the editable layout.
    fn caret_width(font: slate_core::font::FSlateFontInfo) -> f32 {
        let height = slate_core::font::FSlateFontRenderer::measure("", font)
            .map_or(i32::from(font.pixels()), |m| m.1);
        (height as f32 * 0.08).clamp(1., 2.)
    }

    /// Keep the caret in view using the measured prefix without modifying the text run.
    pub(crate) fn paint_run<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        text: Rect,
        font: slate_core::font::FSlateFontInfo,
        focus: A,
    ) {
        self.paint_scrolled(ui, text, font, focus, 0);
    }

    /// Scroll the caret rectangle against the viewport, retaining the offset between key presses.
    fn paint_scrolled<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        mut text: Rect,
        font: slate_core::font::FSlateFontInfo,
        focus: A,
        margin: i32,
    ) {
        let (advance, height, _) = ui
            .transform
            .measure(&self.value[..self.cursor], font)
            .unwrap_or((0, text.height(), 0));
        let width = Self::caret_width(font).round() as i32;
        if self.focused {
            let full = if self.cursor == self.value.len() {
                advance
            } else {
                ui.transform
                    .measure(&self.value, font)
                    .map_or(advance, |v| v.0)
            };
            let viewport = text.width() + 2 * margin;
            let content = full + 2 * margin.max(width);
            let left = margin + advance;
            let right = left + width;
            let offset = self
                .scroll
                .get()
                .min(left)
                .max(right - viewport)
                .clamp(0, (content - viewport).max(0));
            self.scroll.set(offset);
            text.min.x -= offset;
        } else {
            self.scroll.set(0);
        }
        ui.edit_runs.push((focus, text.min.x, font));
        if self.focused
            && let Some(anchor) = self.anchor
            && let Some((other, _, _)) = ui.transform.measure(&self.value[..anchor], font)
            && other != advance
        {
            let left = text.min.x + other.min(advance);
            let right = text.min.x + other.max(advance);
            ui.draw
                .fill(Rect::new(left, text.min.y, right, text.max.y), ACCENT);
        }
        let color = if self.focused { 0xffffff } else { FG };
        if font == slate_core::font::FSlateFontInfo::LOG {
            ui.first_line(text, &self.value, font, color);
        } else {
            ui.label(text, &self.value, font, color);
        }
        if self.focused {
            let x = text.min.x + advance;
            let top = text.min.y + (text.height() - height) / 2;
            ui.draw.fill(Rect::new(x, top, x + width, top + height), FG);
        }
    }
}
