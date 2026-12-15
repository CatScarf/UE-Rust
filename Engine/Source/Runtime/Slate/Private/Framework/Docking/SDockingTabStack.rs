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
    hidden: bool,
}

impl<T: SDockTab> SDockingTabStack<T> {
    /// Open a dock well with one foreground tab.
    pub fn new(tab: T) -> Self {
        Self {
            tabs: vec![(tab, true)],
            active: Some(tab),
            hidden: false,
        }
    }

    /// Overlay the Starship reveal button at the start of the tab content.
    pub fn paint_unhide<A: Copy>(ui: &mut SCanvas<A>, area: Rect, action: A) {
        use slate_core::{
            app_style::FAppStyle,
            layout::{Align, Slot},
            style::FStyleColors as Style,
        };
        let Some(brush) = FAppStyle::brush("Docking.UnhideTabwellButton") else {
            return;
        };
        let mut button = Slot::auto(brush.size, brush.size);
        button.horizontal = Align::Start;
        button.vertical = Align::Start;
        let [mut r] = slate_core::SOverlay::on_arrange_children(area, [button]);
        r.clip(area);
        if r.width() <= 0 || r.height() <= 0 {
            return;
        }
        ui.hit(r, action);
        let tint = if r.contains(ui.pointer) {
            Style::PRIMARY_HOVER
        } else {
            Style::PRIMARY
        };
        let saved = ui.draw.clip;
        ui.draw.set_clip(r);
        let tint = ui.icon_highlight(r, crate::Icon::UnhideTabWell, tint);
        ui.icon(
            r.min.x + brush.size / 2,
            r.min.y + brush.size / 2,
            crate::Icon::UnhideTabWell,
            tint,
        );
        ui.draw.set_clip(saved);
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

    /// Keep every open tab reachable when another tab joins a collapsed stack.
    pub fn can_hide(&self) -> bool {
        self.tabs.iter().filter(|(_, open)| *open).count() == 1
    }

    /// Collapse only singleton wells and retain the preference across closing and reopening.
    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden && self.tabs.iter().filter(|(_, open)| *open).count() <= 1;
    }

    /// Report the stored native HideTabWell state.
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// Allocate the remaining stack height to the foreground panel.
    pub fn content(&self, area: Rect) -> Rect {
        use slate_core::layout::{SVerticalBox, Slot};
        let height = if self.hidden {
            0
        } else {
            Self::MINOR_HEIGHT.min(area.height().max(0))
        };
        SVerticalBox::on_arrange_children(area, &[Slot::auto(0, height), Slot::fill(1)])[1]
    }

    /// Retain the previous slot when closing or reopening a panel.
    pub(crate) fn show(&mut self, tab: T, show: bool) {
        let Some(index) = self.tabs.iter().position(|(t, _)| *t == tab) else {
            return;
        };
        self.tabs[index].1 = show;
        self.set_hidden(self.hidden);
        if show {
            self.active = Some(tab);
        } else if self.active == Some(tab) {
            self.active = self.tabs[index + 1..]
                .iter()
                .chain(self.tabs[..index].iter().rev())
                .find(|(_, open)| *open)
                .map(|&(t, _)| t);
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
        self.set_hidden(self.hidden);
        self.active = Some(tab);
    }

    /// Reserve Windows menu and application icon space above a major tab well.
    pub fn window_margin_for_chromes() -> slate_core::layout::FMargin {
        let icon = slate_core::app_style::FAppStyle::brush("AppIcon").map_or(0, |brush| brush.size);
        slate_core::layout::FMargin {
            left: icon + 20,
            top: 25,
            ..Default::default()
        }
    }

    /// Share the mounted foreground box between tab roles and keep inactive wells transparent.
    fn paint_foreground<A: Copy>(ui: &mut SCanvas<A>, bounds: Rect, active: bool) {
        if std::env::var_os("UE_ENGINE_DIR").is_some_and(|p| !p.is_empty())
            && let Some(mut brush) =
                slate_core::app_style::FAppStyle::brush("Docking.Tab.Foreground")
        {
            if !active {
                brush.tint[3] = (0.8f32 * 255.).round() as u8;
            }
            ui.draw.elements.push((
                ui.draw.clip,
                slate_core::FSlateDrawElement::Brush(bounds, brush, PANEL),
            ));
        } else {
            ui.draw
                .rounded(bounds, if active { PANEL } else { HEADER }, 4);
        }
    }

    pub const MAJOR_WIDTH: i32 = 210;
    /// Center an icon-only major tab using the tab style's size override.
    pub fn paint_unlabeled<A: Copy>(
        ui: &mut SCanvas<A>,
        r: Rect,
        icon: crate::Icon,
        action: A,
        active: bool,
    ) {
        ui.hit(r, action);
        if active || r.contains(ui.pointer) {
            Self::paint_foreground(ui, r, active);
        }
        let tint = ui.icon_highlight(r, icon, if active { 0xffffff } else { FG });
        ui.brush(
            r.min.x + r.width() / 2,
            r.min.y + r.height() / 2,
            icon,
            tint,
            Some(Self::ICON_SIZE),
        );
    }

    pub const UNLABELED_WIDTH: i32 = 32;
    const ICON_SIZE: i32 = 16;
    const ICON_BORDER: i32 = 4;
    const MAJOR_PADDING: i32 = 4;
    const VERTICAL_PADDING_SCALE: f32 = 0.85;
    pub const MAJOR_DESIRED_HEIGHT: f32 = (Self::ICON_SIZE + 2 * Self::ICON_BORDER) as f32
        + 2.0 * Self::MAJOR_PADDING as f32 * Self::VERTICAL_PADDING_SCALE;
    pub const MAJOR_HEIGHT: i32 = (Self::MAJOR_DESIRED_HEIGHT + 0.5) as i32;

    /// Arrange the foreground major tab with its icon border and localized title.
    pub fn paint_major<A: Copy>(
        ui: &mut SCanvas<A>,
        bounds: Rect,
        icon: crate::Icon,
        title: &str,
        tint: slate_core::Color,
    ) {
        use slate_core::layout::{FMargin, SHorizontalBox, Slot};
        let saved = ui.draw.clip;
        let mut clip = bounds;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        Self::paint_foreground(ui, bounds, true);
        let content = FMargin {
            left: Self::MAJOR_PADDING,
            right: 10,
            ..FMargin::default()
        }
        .inset(bounds);
        let mut image = Slot::auto(Self::ICON_SIZE, Self::ICON_SIZE);
        image.padding = FMargin::symmetric(Self::ICON_BORDER, Self::ICON_BORDER);
        image.padding.right += 5;
        let slots = SHorizontalBox::on_arrange_children(content, &[image, Slot::fill(1)]);
        let tint = ui.icon_highlight(slots[0], icon, tint);
        ui.icon(
            slots[0].min.x + slots[0].width() / 2,
            slots[0].min.y + slots[0].height() / 2,
            icon,
            tint,
        );
        ui.centered_label(
            slots[1],
            title,
            slate_core::font::FSlateFontInfo::NORMAL,
            0xffffff,
        );
        ui.draw.set_clip(saved);
    }

    pub const MINOR_WIDTH: i32 = 160;
    pub const MINOR_HEIGHT: i32 = 25;
    pub const GAP: i32 = 2;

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

            let mut accent = Slot::auto(0, 2);
            accent.vertical = Align::Start;
            let [base, line] =
                slate_core::SOverlay::on_arrange_children(rect, [Slot::fill(1), accent]);
            if active || hover {
                Self::paint_foreground(ui, base, active);
            }
            let inner = content.arrange(base);
            if active && headers.len() > 1 {
                ui.draw.fill(line, ACCENT);
            }
            let mut image = Slot::auto(16, 16);
            image.vertical = Align::Center;
            let mut leading = image;
            // Minor tabs inherit the dock style's one-unit icon border.
            leading.padding = FMargin::symmetric(1, 1);
            leading.padding.right += 5;
            let mut text = Slot::fill(1);
            text.padding = FMargin::symmetric(0, 1);
            // The close button wraps its image-sized spacer with asymmetric content padding.
            let (button, edges) = image.centered_height(inner, 1.5);
            let cells = SHorizontalBox::on_arrange_children(inner, &[leading, text, button]);
            let (icon, title) = tab.label();
            let tint = if active { FG } else { MUTED };
            ui.draw.set_clip(rect);
            let image_tint = ui.icon_highlight(cells[0], icon, tint);
            ui.icon(cells[0].min.x + 8, cells[0].min.y + 8, icon, image_tint);
            ui.label(
                cells[1],
                title,
                slate_core::font::FSlateFontInfo::NORMAL,
                tint,
            );
            if active || hover {
                let close_rect = cells[2];
                ui.hit(close_rect, close(tab));
                let tint = ui.icon_highlight(close_rect, crate::Icon::TabClose, FG);
                let start = ui.draw.elements.len();
                ui.icon(
                    close_rect.min.x + close_rect.width() / 2,
                    close_rect.min.y + close_rect.height() / 2,
                    crate::Icon::TabClose,
                    tint,
                );
                ui.draw.fit_brush(start, close_rect, 1.);
                ui.draw.arrange_vertical(start, edges[0], edges[1]);
            }
            ui.draw.set_clip(r);
        }
        ui.draw.set_clip(saved);
    }
}
