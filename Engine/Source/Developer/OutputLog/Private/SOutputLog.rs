use slate_core::FText;
use slate_core::Rect;
use std::{collections::VecDeque, io, sync::mpsc};

#[derive(Clone)]
pub struct FOutputDevice(mpsc::SyncSender<String>);

impl FOutputDevice {
    /// Connect the tracing formatter to the editor without sharing UI state between threads.
    pub fn channel() -> (Self, mpsc::Receiver<String>) {
        let (tx, rx) = mpsc::sync_channel(1024);
        (Self(tx), rx)
    }
}

impl io::Write for FOutputDevice {
    /// Deliver formatted tracing events without blocking the game thread.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let message = String::from_utf8_lossy(bytes).into_owned();
        self.0
            .try_send(message)
            .map_err(|e| io::Error::other(format!("Output Log delivery failed: {e}")))?;
        Ok(bytes.len())
    }

    /// The channel owns every submitted message immediately.
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
pub struct SOutputLog {
    lines: VecDeque<String>,
    pub open: bool,
    pub input: slate::SSearchBox,
    suggestions: Vec<&'static str>,
    active: Option<usize>,
    history: VecDeque<String>,
    position: Option<usize>,
    draft: String,
    offset: usize,
}

impl SOutputLog {
    /// Append each formatted line while retaining a bounded scrollback.
    pub fn append(&mut self, record: &str) {
        for line in record.lines() {
            if self.lines.len() == 1024 {
                self.lines.pop_front();
            }
            self.lines.push_back(line.to_string());
            if self.offset != 0 {
                self.offset = (self.offset + 1).min(self.lines.len() - 1);
            }
        }
    }

    /// Clear displayed messages independently of command history.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.offset = 0;
    }

    /// Scroll through recent messages, keeping the newest visible at zero.
    pub fn scroll(&mut self, rows: i32) {
        self.offset = self
            .offset
            .saturating_add_signed(rows as isize)
            .min(self.lines.len().saturating_sub(1));
    }

    /// Recall previous commands and restore any unfinished input on Down.
    fn recall(&mut self, older: bool) {
        if self.history.is_empty() {
            return;
        }
        if self.position.is_none() {
            self.draft = self.input.text().to_string();
        }
        let end = self.history.len();
        let index = self
            .position
            .unwrap_or(end)
            .saturating_add_signed(if older { -1 } else { 1 })
            .min(end);
        self.position = (index < end).then_some(index);
        self.input.clear();
        for c in self.history.get(index).unwrap_or(&self.draft).chars() {
            self.input.insert(c);
        }
    }

    /// Rebuild completions on edits, prioritizing command prefixes over substring matches.
    pub fn suggest(&mut self, names: impl Iterator<Item = &'static str>) {
        self.dismiss();
        self.position = None;
        let query = self.input.text().to_ascii_lowercase();
        if query.is_empty() {
            return;
        }
        self.suggestions
            .extend(names.filter(|s| s.to_ascii_lowercase().contains(&query)));
        self.suggestions
            .sort_by_key(|s| (!s.to_ascii_lowercase().starts_with(&query), *s));
    }

    /// Close the popup without discarding the current command.
    pub fn dismiss(&mut self) {
        self.suggestions.clear();
        self.active = None;
    }

    /// Place the suggestion menu above the console and keep the active row in view.
    pub fn paint_suggestions<A: Copy>(
        &self,
        ui: &mut slate::SCanvas<A>,
        input: Rect,
        choose: fn(&'static str) -> A,
        focus: A,
    ) {
        if !self.input.focused || self.suggestions.is_empty() {
            return;
        }
        use slate_core::font::FSlateFontInfo;
        use slate_core::layout::FMargin;
        let bounds = ui.draw.bounds;
        let font = FSlateFontInfo::LOG;
        let size = |s: &str| {
            ui.transform
                .measure(s, font)
                .map_or((0, i32::from(font.pixels())), |m| (m.0, m.1))
        };
        let width = self
            .suggestions
            .iter()
            .map(|s| size(s).0)
            .max()
            .unwrap_or_default()
            .max(300)
            .min((bounds.width() - 12).max(0));
        let height = 250.min(input.min.y - bounds.min.y - 4);
        let line = size("M").1.max(1);
        if height < line || width == 0 {
            return;
        }
        let x = input.min.x.min(bounds.max.x - width - 4);
        let menu = Rect::new(x, input.min.y - height - 4, x + width + 4, input.min.y);
        let inner = FMargin::symmetric(2, 2).inset(menu);
        let visible = (height / line) as usize;
        let first = (self.active.unwrap_or_default() + 1).saturating_sub(visible);
        ui.draw.fill(menu, slate::PANEL);
        ui.hit(menu, focus);
        for (index, name) in self
            .suggestions
            .iter()
            .enumerate()
            .skip(first)
            .take(visible)
        {
            let y = inner.min.y + line * (index - first) as i32;
            let row = Rect::new(inner.min.x, y, inner.max.x, y + line);
            ui.hit(row, choose(name));
            if self.active == Some(index) {
                ui.draw.fill(row, slate::ACCENT);
            } else if row.contains(ui.pointer) {
                ui.draw.fill(row, slate::HEADER);
            }
            ui.label(row, name, font, slate::FG);
        }
    }

    /// Route command editing keys and return completed commands to the owning editor.
    pub fn key(&mut self, key: usize) -> Option<String> {
        if !self.input.focused {
            return None;
        }
        let count = self.suggestions.len();
        match key {
            9 | 38 | 40 if count > 0 => {
                let index = if key == 38 {
                    self.active
                        .unwrap_or_default()
                        .checked_sub(1)
                        .unwrap_or(count - 1)
                } else {
                    self.active.map_or(0, |i| (i + 1) % count)
                };
                self.active = Some(index);
                self.input.set_text(self.suggestions[index]);
            }
            27 if count > 0 => self.dismiss(),
            38 | 40 => self.recall(key == 38),
            13 => {
                self.dismiss();
                let cmd = self.input.text().trim().to_string();
                self.input.clear();
                self.position = None;
                self.offset = 0;
                if cmd.is_empty() {
                    return None;
                }
                if self.history.back() != Some(&cmd) {
                    if self.history.len() == 64 {
                        self.history.pop_front();
                    }
                    self.history.push_back(cmd.clone());
                }
                return Some(cmd);
            }
            27 => {
                self.input.focused = false;
                self.open = false;
                self.position = None;
            }
            _ => {
                self.input.key(key);
            }
        }
        None
    }

    /// Place the log drawer above the bottom status strip.
    pub fn bounds(w: i32, h: i32) -> Rect {
        Rect::new(4, (h - 36 - (h / 3).clamp(115, 360)).max(0), w - 4, h - 36)
    }

    /// Paint clipped, timestamped output with the newest line at the bottom.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut slate::SCanvas<A>,
        r: Rect,
        toggle: A,
        clear: A,
        focus: A,
    ) {
        let saved = ui.draw.clip;
        ui.draw.set_clip(r);
        ui.hit(r, focus);
        ui.draw.fill(r, slate::RECESSED);
        let (x, y, right) = (r.min.x, r.min.y, r.max.x);
        ui.draw.fill(Rect::new(x, y, right, y + 28), slate::PANEL);
        ui.draw.text(
            x + 13,
            y + 19,
            FText::localized("StatusBar", "StatusBar_OutputLogButton", "Output Log"),
            14,
            slate::FG,
        );
        ui.button(
            Rect::new(right - 110, y, right - 35, y + 28),
            FText::localized("OutputLog", "ClearLogLabel", "Clear Log"),
            clear,
            false,
        );
        ui.button(Rect::new(right - 32, y, right, y + 28), "×", toggle, false);
        let count = ((r.height() - 34) / 18).max(0) as usize;
        let end = self
            .lines
            .len()
            .saturating_sub(self.offset.min(self.lines.len().saturating_sub(count)));
        for (i, line) in self.lines.range(end.saturating_sub(count)..end).enumerate() {
            let color = if line.contains("ERROR") {
                0xff7070
            } else if line.contains("WARN") {
                0xf4bd60
            } else if line.contains("Cmd:") {
                0x8ce0d5
            } else {
                slate::FG
            };
            let top = y + 31 + i as i32 * 18;
            if i % 2 == 0 {
                ui.draw
                    .fill(Rect::new(x, top, right, top + 18), slate::HEADER);
            }
            let limit = r.width().max(1) as usize / 5;
            ui.draw.text(
                x + 11,
                top + 14,
                line.chars().take(limit).collect::<String>(),
                13,
                color,
            );
        }
        if self.lines.is_empty() {
            ui.draw
                .text(x + 10, y + 52, "No messages", 13, slate::MUTED);
        }
        ui.draw.set_clip(saved);
    }
}
