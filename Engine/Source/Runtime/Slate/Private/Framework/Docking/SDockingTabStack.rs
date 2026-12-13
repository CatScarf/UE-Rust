use crate::{ACCENT, BACKGROUND, FG, HEADER, MUTED, PANEL, SCanvas};
use slate_core::Rect;

pub trait SDockTab: Copy + Eq {
    /// Provide the icon and localized tab title.
    fn label(self) -> (crate::Icon, &'static str);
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

    /// Enumerate persisted tab order, including closed tabs.
    pub fn entries(&self) -> &[(T, bool)] {
        &self.tabs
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

    pub const MINOR_WIDTH: i32 = 160;
    pub const MINOR_HEIGHT: i32 = 25;
    const GAP: i32 = 2;

    /// Share the minor tab well between visible siblings, including negative overlap.
    fn headers(&self, r: Rect) -> Vec<(T, Rect)> {
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .filter_map(|(tab, v)| v.then_some(*tab))
            .collect();
        let count = tabs.len() as i32;
        let available = (r.width() - Self::GAP * (count - 1).max(0))
            .max(0)
            .min(count * Self::MINOR_WIDTH);
        let boundary = |i: i32| (i * available + count / 2) / count.max(1);
        tabs.into_iter()
            .enumerate()
            .map(|(index, tab)| {
                let i = index as i32;
                let left = r.min.x + i * Self::GAP;
                (
                    tab,
                    Rect::new(
                        left + boundary(i),
                        r.min.y,
                        left + boundary(i + 1),
                        r.max.y.min(r.min.y + Self::MINOR_HEIGHT),
                    ),
                )
            })
            .collect()
    }

    /// Compare against the same tab centers used for painting and hit testing.
    pub fn insertion(&self, r: Rect, x: i32, dragged: T) -> usize {
        self.headers(r)
            .iter()
            .filter(|(tab, rect)| *tab != dragged && rect.min.x + rect.width() / 2 < x)
            .count()
    }

    /// Compose the foreground, title and close control inside a minor tab.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        press: fn(T) -> A,
        close: fn(T) -> A,
    ) {
        use slate_core::layout::{Align, FMargin, SHorizontalBox, Slot};
        let saved = ui.draw.clip;
        ui.draw.set_clip(r);
        let headers = self.headers(r);
        ui.draw.fill(
            Rect::new(r.min.x, r.min.y, r.max.x, r.min.y + Self::MINOR_HEIGHT),
            BACKGROUND,
        );
        for &(tab, rect) in &headers {
            let active = self.active == Some(tab);
            let hover = rect.contains(ui.pointer);
            ui.hit(rect, press(tab));
            let mut content = Slot::fill(1);
            content.padding = FMargin {
                left: 4,
                top: 3,
                right: 10,
                bottom: 4,
            };
            let border = crate::SBorder {
                child: content,
                color: if active {
                    PANEL
                } else if hover {
                    HEADER
                } else {
                    0x1c1c1c
                },
                radius: 4,
                desired_size_scale: [1., 1.],
            };
            let mut accent = Slot::auto(0, 2);
            accent.vertical = Align::Start;
            let [base, line] =
                slate_core::SOverlay::on_arrange_children(rect, [Slot::fill(1), accent]);
            let inner = border.paint(ui, base);
            if active && headers.len() > 1 {
                ui.draw.fill(line, ACCENT);
            }
            let mut image = Slot::auto(16, 16);
            image.vertical = Align::Center;
            let mut leading = image;
            leading.padding.right = 5;
            let mut text = Slot::fill(1);
            text.padding = FMargin::symmetric(0, 1);
            let cells = SHorizontalBox::on_arrange_children(inner, &[leading, text, image]);
            let (icon, title) = tab.label();
            let tint = if active { FG } else { MUTED };
            ui.draw.set_clip(rect);
            ui.icon(cells[0].min.x + 8, cells[0].min.y + 8, icon, tint);
            ui.label(
                cells[1],
                title,
                slate_core::font::FSlateFontInfo::NORMAL,
                tint,
            );
            if active || hover {
                let close_rect = cells[2];
                ui.hit(close_rect, close(tab));
                ui.icon(
                    close_rect.min.x + 8,
                    close_rect.min.y + 8,
                    crate::Icon::TabClose,
                    if close_rect.contains(ui.pointer) {
                        0xffffff
                    } else {
                        FG
                    },
                );
            }
            ui.draw.set_clip(r);
        }
        ui.draw.set_clip(saved);
    }
}
