use crate::{ACCENT, BACKGROUND, FG, HEADER, MUTED, PANEL, SCanvas};
use slate_core::Rect;

pub trait SDockTab: Copy + Eq {
    /// Provide the icon and localized tab title.
    fn label(self) -> (&'static str, &'static str);
}

#[derive(Clone)]
pub struct SDockingTabStack<T> {
    tabs: Vec<(T, bool)>,
    active: Option<T>,
}

impl<T: SDockTab> SDockingTabStack<T> {
    /// Open a dock well with one foreground tab.
    pub(crate) fn new(tab: T) -> Self {
        Self {
            tabs: vec![(tab, true)],
            active: Some(tab),
        }
    }

    /// Report the panel responsible for painting the body.
    pub fn foreground(&self) -> Option<T> {
        self.active
    }

    /// Find a tab even when it is closed.
    pub(crate) fn contains(&self, tab: T) -> bool {
        self.tabs.iter().any(|&(t, _)| t == tab)
    }

    /// Check whether the tab has an entry in the visible strip.
    pub(crate) fn visible(&self, tab: T) -> bool {
        self.tabs.contains(&(tab, true))
    }

    /// Retain the previous slot when closing or reopening a panel.
    pub(crate) fn show(&mut self, tab: T, show: bool) {
        if let Some((_, visible)) = self.tabs.iter_mut().find(|(t, _)| *t == tab) {
            *visible = show;
            if show {
                self.active = Some(tab);
            } else if self.active == Some(tab) {
                self.active = self.tabs.iter().find(|(_, v)| *v).map(|&(t, _)| t);
            }
        }
    }

    /// Detach a tab and reveal the next available panel.
    pub(crate) fn remove(&mut self, tab: T) {
        self.show(tab, false);
        self.tabs.retain(|&(t, _)| t != tab);
    }

    /// Insert into a visible slot, preserving any closed siblings.
    pub(crate) fn insert(&mut self, tab: T, index: usize) {
        let pos = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, (_, open))| *open)
            .nth(index)
            .map_or(self.tabs.len(), |(i, _)| i);
        self.tabs.insert(pos, (tab, true));
        self.active = Some(tab);
    }

    /// Distribute available space across visible headers.
    fn width(&self, r: Rect) -> i32 {
        (r.width() / self.tabs.iter().filter(|(_, v)| *v).count().max(1) as i32).clamp(1, 164)
    }

    /// Find the visible insertion point nearest the pointer.
    pub fn insertion(&self, r: Rect, x: i32, dragged: T) -> usize {
        let width = self.width(r);
        self.tabs
            .iter()
            .filter(|(_, v)| *v)
            .enumerate()
            .filter(|(i, (t, _))| *t != dragged && r.min.x + *i as i32 * width + width / 2 < x)
            .count()
    }

    /// Paint the strip above a dock body and route close icons separately.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        press: fn(T) -> A,
        close: fn(T) -> A,
    ) {
        let saved = ui.draw.clip;
        let y = r.min.y;
        ui.draw.set_clip(r);
        ui.draw
            .fill(Rect::new(r.min.x, y, r.max.x, y + 30), BACKGROUND);
        let width = self.width(r);
        let mut x = r.min.x;
        for &(tab, _) in self.tabs.iter().filter(|(_, v)| *v) {
            let rect = Rect::new(x, y, x + width - 1, y + 30);
            let active = self.active == Some(tab);
            let hover = rect.contains(ui.pointer);
            ui.draw.set_clip(r);
            ui.hit(rect, press(tab));
            ui.draw.rounded(
                rect,
                if active {
                    PANEL
                } else if hover {
                    HEADER
                } else {
                    0x1c1c1c
                },
                4,
            );
            if active && self.tabs.iter().filter(|(_, shown)| *shown).count() > 1 {
                ui.draw.fill(Rect::new(x, y, rect.max.x, y + 2), ACCENT);
            }
            let (icon, title) = tab.label();
            let mut label = Rect::new(x, y, x + width - 25, y + 30);
            label.clip(r);
            ui.draw.set_clip(label);
            let tint = if active { FG } else { MUTED };
            match icon {
                "☷" => {
                    for i in 0..3 {
                        ui.draw.fill(
                            Rect::new(x + 7, y + 6 + i * 5, x + 19 - i * 2, y + 9 + i * 5),
                            tint,
                        );
                    }
                }
                "☰" => ui.icon(x + 13, y + 13, crate::Icon::Pencil, tint),
                _ => ui.draw.text(x + 9, y + 20, icon, 14, tint),
            }
            ui.draw
                .text(x + 30, y + 20, title, 14, if active { FG } else { MUTED });
            ui.draw.set_clip(r);
            if active || hover {
                ui.button(
                    Rect::new(x + width - 26, y + 3, x + width - 2, y + 27),
                    "×",
                    close(tab),
                    false,
                );
            }
            x += width;
        }
        ui.draw.set_clip(saved);
    }
}
