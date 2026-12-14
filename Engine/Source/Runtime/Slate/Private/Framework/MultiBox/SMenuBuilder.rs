use super::{EUserInterfaceActionType as Kind, SMenuEntryBlock as Entry};
use crate::{Icon, SCanvas, SMenuAnchor, SSearchBox};
use slate_core::{
    FText, Rect, font::FSlateFontInfo as Font, layout::FMargin, style::FStyleColors as Style,
};

pub struct FMenuBuilder<A> {
    rows: Vec<FMenuBlock<A>>,
}

enum FMenuBlock<A> {
    Heading(String),
    Separator,
    Command {
        entry: Entry<A>,
        icon: Option<Icon>,
        shortcut: &'static str,
        enabled: bool,
        arrow: bool,
    },
}

pub struct FMenuSearch<'a, A> {
    pub field: &'a SSearchBox,
    pub focus: A,
    pub clear: A,
    pub first: usize,
}

impl<A> Default for FMenuBuilder<A> {
    /// Start with an empty list until a section or command is registered.
    fn default() -> Self {
        Self { rows: Vec::new() }
    }
}

impl<A: Copy + PartialEq> FMenuBuilder<A> {
    const MARGIN: i32 = 4;
    const ICON: i32 = 16;
    const HEADING: Font = Font {
        points: 7,
        ..Font::NORMAL_BOLD
    };

    /// Start a named section and keep its heading linked to visible results.
    pub fn section(&mut self, title: &str) {
        self.rows.push(FMenuBlock::Heading(title.to_owned()));
    }

    /// Insert a plain rule between adjacent command groups.
    pub fn separator(&mut self) {
        self.rows.push(FMenuBlock::Separator);
    }

    /// Register a command with optional artwork, shortcut and availability.
    pub fn add(
        &mut self,
        entry: Entry<A>,
        icon: Option<Icon>,
        shortcut: &'static str,
        enabled: bool,
        arrow: bool,
    ) {
        self.rows.push(FMenuBlock::Command {
            entry,
            icon,
            shortcut,
            enabled,
            arrow,
        });
    }

    /// Filter labels and shortcuts together without leaving orphaned headings.
    fn filtered(&self, query: &str) -> Vec<&FMenuBlock<A>> {
        let query = query.to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        if words.is_empty() {
            return self.rows.iter().collect();
        }
        let mut rows = Vec::new();
        let mut pending = None;
        let mut heading = String::new();
        for block in &self.rows {
            match block {
                FMenuBlock::Heading(text) => {
                    heading = text.to_lowercase();
                    pending = Some(block);
                }
                FMenuBlock::Separator => {}
                FMenuBlock::Command {
                    entry, shortcut, ..
                } => {
                    let candidate =
                        format!("{} {} {}", heading, entry.label, shortcut).to_lowercase();
                    if words.iter().all(|w| candidate.contains(w)) {
                        if let Some(header) = pending.take() {
                            rows.push(header);
                        }
                        rows.push(block);
                    }
                }
            }
        }
        rows
    }

    /// Reserve linked indicator and icon columns across the whole popup.
    fn measure(&self, ui: &SCanvas<A>) -> (i32, bool, bool) {
        let mut labels = 0;
        let mut trailing = 0;
        let mut marks = false;
        let mut images = false;
        let width = |s: &str, font| {
            ui.transform
                .measure(s, font)
                .map_or(s.chars().count() as i32 * 8, |m| m.0)
        };
        for block in &self.rows {
            match block {
                FMenuBlock::Heading(title) => labels = labels.max(width(title, Self::HEADING)),
                FMenuBlock::Separator => {}
                FMenuBlock::Command {
                    entry,
                    icon,
                    shortcut,
                    arrow,
                    ..
                } => {
                    marks |= matches!(entry.kind, Kind::ToggleButton(_) | Kind::RadioButton(_));
                    images |= icon.is_some();
                    labels = labels.max(width(&entry.label, Font::NORMAL));
                    trailing =
                        trailing.max(width(shortcut, Font::SMALL) + i32::from(*arrow) * Self::ICON);
                }
            }
        }
        let leading = if marks {
            2 * Self::ICON + 2 * Self::MARGIN
        } else {
            Self::ICON + 2 * Self::MARGIN
        };
        let image = if images { Self::ICON + Self::MARGIN } else { 0 };
        let gap = if trailing > 0 {
            2 * Self::ICON
        } else {
            Self::MARGIN
        };
        (
            leading + image + labels + gap + trailing + 3 * Self::MARGIN,
            marks,
            images,
        )
    }

    /// Compute each row's desired height from the indicator and the icon slots.
    fn height(block: &FMenuBlock<A>, marks: bool) -> i32 {
        match block {
            FMenuBlock::Heading(_) => Self::ICON + Self::MARGIN + 2,
            FMenuBlock::Separator => 2 * Self::MARGIN + 3,
            FMenuBlock::Command { .. } => {
                if marks {
                    Self::ICON + 2 * Self::MARGIN
                } else {
                    Self::ICON + Self::MARGIN + 2
                }
            }
        }
    }

    /// Paint a small heading with a rule filling the remaining caption width.
    fn heading(ui: &mut SCanvas<A>, row: Rect, text: &str) {
        let mut band = FMargin::symmetric(3 * Self::MARGIN, 0).inset(row);
        let color = Style::disabled(Style::FOREGROUND, Style::DROPDOWN);
        if !text.is_empty() {
            ui.label(band, text, Self::HEADING, color);
            band.min.x += ui
                .transform
                .measure(text, Self::HEADING)
                .map_or(text.len() as i32 * 6, |m| m.0)
                + 3 * Self::MARGIN;
        }
        let mid = row.min.y + row.height() / 2;
        if band.min.x < band.max.x {
            ui.draw
                .fill(Rect::new(band.min.x, mid, band.max.x, mid + 1), color);
        }
    }

    /// Keep the shortcut column aligned against the trailing submenu gutter.
    fn row(ui: &mut SCanvas<A>, row: Rect, block: &FMenuBlock<A>, marks: bool, images: bool) {
        let FMenuBlock::Command {
            entry,
            icon,
            shortcut,
            enabled,
            arrow,
        } = block
        else {
            return;
        };
        let start = ui.hits.len();
        if matches!(entry.kind, Kind::Numeric(_) | Kind::Integer(_)) {
            entry.paint(ui, row);
            ui.menu_row(start, entry.submenu);
            return;
        }
        let open = entry.submenu.is_some()
            && entry.submenu == ui.menu_child
            && !ui.draw.clip.contains(ui.pointer);
        let hover = *enabled
            && (open
                || ui
                    .menu_focus
                    .map_or_else(|| row.contains(ui.pointer), |a| a == entry.command));
        if hover {
            ui.draw.fill(row, Style::PRIMARY);
        }
        let tint = if !enabled {
            Style::disabled(Style::FOREGROUND, Style::DROPDOWN)
        } else if hover {
            0xffffff
        } else {
            Style::FOREGROUND
        };
        let mid = row.min.y + row.height() / 2;
        let mut band = FMargin::symmetric(2 * Self::MARGIN, 0).inset(row);
        if marks {
            entry.indicator(ui, Rect::new(band.min.x, mid - 9, band.min.x + 18, mid + 9));
            band.min.x += 2 * Self::ICON;
        } else {
            band.min.x += Self::ICON;
        }
        if *enabled {
            ui.hit(row, entry.command);
        }
        if images {
            if let Some(icon) = icon {
                let slot = Rect::new(band.min.x, mid - 8, band.min.x + 16, mid + 8);
                let image = if *enabled {
                    ui.icon_highlight(slot, *icon, tint)
                } else {
                    tint
                };
                ui.icon(band.min.x + 8, mid, *icon, image);
            }
            band.min.x += Self::ICON + Self::MARGIN;
        }
        if *arrow {
            ui.icon(band.max.x - 5, mid, Icon::SubMenuIndicator, tint);
            band.max.x -= Self::ICON;
        }
        if !shortcut.is_empty() {
            let width = ui
                .transform
                .measure(shortcut, Font::SMALL)
                .map_or(shortcut.len() as i32 * 7, |m| m.0);
            let slot = Rect::new(band.max.x - width, row.min.y, band.max.x, row.max.y);
            ui.label(slot, shortcut, Font::SMALL, tint);
            band.max.x = slot.min.x - Self::MARGIN;
        }
        if band.width() > 0 {
            ui.label(band, &entry.label, Font::NORMAL, tint);
        }
        ui.menu_row(start, entry.submenu);
    }

    /// Arrange a searchable menu against its owner with a fixed search row and scrollable commands.
    pub fn popup(
        &self,
        ui: &mut SCanvas<A>,
        anchor: SMenuAnchor,
        dismiss: A,
        search: FMenuSearch<'_, A>,
    ) {
        let (width, marks, images) = self.measure(ui);
        let rows = self.filtered(search.field.text());
        let fixed = 2 * (Self::MARGIN + 6) + 20;
        let content = self
            .rows
            .iter()
            .map(|block| Self::height(block, marks))
            .sum::<i32>();
        let bounds = ui.draw.bounds;
        let panel = anchor.arrange(
            bounds,
            width.max(180),
            (fixed + content + Self::MARGIN).min(bounds.height()),
        );
        let saved = ui.draw.clip;
        if anchor.placement == crate::EMenuPlacement::MenuRight {
            ui.hit(panel, dismiss);
        } else {
            ui.hit(bounds, dismiss);
        }
        ui.draw.set_clip(panel);
        ui.draw.fill(panel, Style::OUTLINE);
        ui.draw
            .fill(FMargin::symmetric(1, 1).inset(panel), Style::DROPDOWN);
        let field = FMargin::symmetric(Self::MARGIN + 6, Self::MARGIN + 6).inset(Rect::new(
            panel.min.x,
            panel.min.y,
            panel.max.x,
            panel.min.y + fixed,
        ));
        search.field.paint(
            ui,
            field,
            FText::by_key(
                "MultiBox",
                "SearchHintStartTyping",
                "Start typing to search",
            ),
            search.focus,
            search.clear,
        );
        let mut top = field.max.y + Self::MARGIN;
        if rows.is_empty() {
            ui.label(
                Rect::new(field.min.x, top, field.max.x, top + 24),
                FText::by_key("MultiBox", "NoResults", "No results"),
                Font::NORMAL,
                crate::MUTED,
            );
        }
        let mut last = rows.len();
        let mut room = panel.max.y - top;
        while last > 0 && room >= Self::height(rows[last - 1], marks) {
            last -= 1;
            room -= Self::height(rows[last], marks);
        }
        let first = search.first.min(last);
        for block in rows.into_iter().skip(first) {
            let height = Self::height(block, marks);
            if top >= panel.max.y {
                break;
            }
            let row = Rect::new(panel.min.x, top, panel.max.x, top + height);
            match block {
                FMenuBlock::Heading(title) => Self::heading(ui, row, title),
                FMenuBlock::Separator => Self::heading(ui, row, ""),
                FMenuBlock::Command { .. } => Self::row(ui, row, block, marks, images),
            }
            top += height;
        }
        ui.draw.set_clip(saved);
    }
}
