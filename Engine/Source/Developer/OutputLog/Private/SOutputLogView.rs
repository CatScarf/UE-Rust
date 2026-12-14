use super::{ELogStyle as Kind, SOutputLog};
use slate::{Icon, SCanvas, SScrollBar};
use slate_core::style::FStyleColors as Style;
use slate_core::{FText, Point, Rect, font::FSlateFontInfo as Font, layout::FMargin};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ELogMenu {
    Filters,
    Settings,
    Categories,
    History,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ELogAction {
    Search,
    ClearSearch,
    Menu(ELogMenu),
    Dock,
    Severity(Kind),
    Category(usize),
    ShowAll,
    Timestamps,
    Bottom,
    History(usize),
    Track(bool),
    Dismiss,
}

pub struct FLogCommands<A> {
    pub command: fn(ELogAction) -> A,
    pub clear: A,
    pub console: A,
    pub clear_input: A,
}

use ELogAction as Cmd;
use ELogMenu as Menu;

const GAP: i32 = 4;
const LINE: i32 = 22;
const ICON: i32 = 16;

/// Resolve labels from the output log module's resource namespace.
fn label(key: &str, source: &'static str) -> &'static str {
    FText::by_key("SOutputLog", key, source)
}

struct FLogLayout {
    text: Rect,
    row: i32,
    vertical: SScrollBar,
    horizontal: SScrollBar,
}

impl SOutputLog {
    /// Compute both axes together so the last row remains visible when a horizontal bar appears.
    fn arrange(&self, r: Rect, transform: slate_core::FSlateLayoutTransform) -> FLogLayout {
        let inner = FMargin::symmetric(3, 3).inset(r);
        let mut frame = Rect::new(
            inner.min.x,
            inner.min.y + LINE + 2 * GAP,
            inner.max.x,
            inner.max.y - LINE,
        );
        frame = FMargin::symmetric(2, 2).inset(frame);
        let (advance, row, _) = transform
            .measure("MMMMMMMM", Font::LOG)
            .unwrap_or((64, 14, 0));
        let row = row.max(1);
        let mut columns = 0;
        let mut count = 0;
        for msg in self.lines.iter().filter(|m| self.filter.allows(m)) {
            columns = columns.max(
                msg.columns
                    + if self.timestamps {
                        msg.raw.len() - msg.text(false).len()
                    } else {
                        0
                    },
            );
            count += 1;
        }
        let width = (columns.min(i32::MAX as usize) as i32)
            .saturating_mul(advance)
            .saturating_div(8)
            .saturating_add(4 * GAP);
        let height = count * row;
        let mut viewport = frame;
        for _ in 0..2 {
            if height > viewport.height() {
                viewport.max.x = frame.max.x - SScrollBar::SLOT_WIDTH;
            }
            if width > viewport.width() {
                viewport.max.y = frame.max.y - SScrollBar::SLOT_WIDTH;
            }
        }
        let mut vertical = frame;
        vertical.max.y = viewport.max.y;
        let mut horizontal = frame;
        horizontal.max.x = viewport.max.x;
        let end = (height - viewport.height()).max(0);
        let offset = end.saturating_sub((self.offset as i32).saturating_mul(row));
        FLogLayout {
            text: FMargin::symmetric(2 * GAP, 0).inset(viewport),
            row,
            vertical: SScrollBar::vertical(vertical, height, offset),
            horizontal: SScrollBar::horizontal(horizontal, width, self.horizontal),
        }
    }

    /// Return the track and the current line height for a captured scrollbar.
    pub fn track(
        &self,
        r: Rect,
        transform: slate_core::FSlateLayoutTransform,
        horizontal: bool,
    ) -> (SScrollBar, i32) {
        let layout = self.arrange(r, transform);
        (
            if horizontal {
                layout.horizontal
            } else {
                layout.vertical
            },
            layout.row,
        )
    }

    /// Maintain vertical scrollback relative to the tail while dragging either axis.
    pub fn drag(&mut self, bar: SScrollBar, line: i32, p: Point, horizontal: bool, grab: i32) {
        if horizontal {
            self.horizontal = bar.drag_x(p.x, grab)
        } else {
            self.offset = ((bar.range - bar.drag(p.y, grab) + line - 1) / line) as usize
        }
    }

    /// Reserve the icon, caption and optional combo arrow using the current font metrics.
    fn tool_width<A: Copy>(ui: &SCanvas<A>, title: &str, combo: bool) -> i32 {
        ICON + 4 * GAP
            + if combo { ICON } else { 0 }
            + ui.transform
                .measure(title, Font::NORMAL)
                .map_or(title.len() as i32 * 7, |m| m.0)
    }

    /// Bind a tool and restrict icon highlighting to the image slot.
    fn tool<A: Copy>(
        ui: &mut SCanvas<A>,
        slot: Rect,
        title: &str,
        icon: Icon,
        combo: bool,
        action: A,
    ) {
        if slot.width() < ICON {
            return;
        }
        ui.hit(slot, action);
        if slot.contains(ui.pointer) {
            ui.draw.rounded(slot, Style::HOVER, 4);
        }
        let mid = slot.min.y + slot.height() / 2;
        let image = Rect::new(
            slot.min.x + GAP,
            mid - ICON / 2,
            slot.min.x + GAP + ICON,
            mid + ICON / 2,
        );
        let tint = ui.icon_highlight(image, icon, slate::FG);
        ui.icon(image.min.x + ICON / 2, mid, icon, tint);
        let mut caption = slot;
        caption.min.x = image.max.x + GAP;
        if combo {
            caption.max.x -= ICON + GAP;
            ui.icon(caption.max.x + ICON / 2, mid, Icon::ComboArrow, slate::FG);
        }
        if caption.width() > 0 {
            ui.label(caption, title, Font::NORMAL, slate::FG);
        }
    }

    /// Allocate the search box after measuring localized auto-width commands.
    fn toolbar<A: Copy>(&self, ui: &mut SCanvas<A>, mut r: Rect, cmd: fn(Cmd) -> A, drawer: bool) {
        let dock = if self.docked {
            label("FocusOnDocked", "Focus on Docked")
        } else {
            label("DockInLayout", "Dock in Layout")
        };
        for (title, icon, action) in [
            (
                label("SettingsButton", "Settings"),
                Icon::Settings,
                Cmd::Menu(Menu::Settings),
            ),
            (dock, Icon::Layout, Cmd::Dock),
            (
                label("Filters", "Filters"),
                Icon::Filter,
                Cmd::Menu(Menu::Filters),
            ),
        ] {
            if !drawer && action == Cmd::Dock {
                continue;
            }
            let combo = action != Cmd::Dock;
            let width = Self::tool_width(ui, title, combo);
            let mut slot = r;
            slot.min.x = (r.max.x - width).max(r.min.x);
            Self::tool(ui, slot, title, icon, combo, cmd(action));
            r.max.x = slot.min.x;
        }
        r.max.x -= GAP;
        if r.width() > ICON {
            self.search.paint(
                ui,
                r,
                label("SearchLogHint", "Search Log"),
                cmd(Cmd::Search),
                cmd(Cmd::ClearSearch),
            );
        }
    }

    /// Share console completion and command history with the main frame.
    fn console<A: Copy>(&self, ui: &mut SCanvas<A>, mut row: Rect, commands: &FLogCommands<A>) {
        let title = label("ConsoleCommandExecutorDisplayName", "Cmd");
        let mut tool = row;
        tool.max.x = tool.min.x + Self::tool_width(ui, title, true);
        Self::tool(
            ui,
            tool,
            title,
            Icon::Terminal,
            true,
            (commands.command)(Cmd::Menu(Menu::History)),
        );
        row.min.x = tool.max.x + GAP;
        if row.width() > ICON {
            self.input.paint_console(
                ui,
                row,
                label("ConsoleCommandExecutorHintText", "Enter Console Command"),
                commands.console,
                commands.clear_input,
            );
        }
    }

    /// Submit only visible text runs to Slate, preserving partially clipped first and last rows.
    fn messages<A: Copy>(&self, ui: &mut SCanvas<A>, layout: FLogLayout, cmd: fn(Cmd) -> A) {
        let saved = ui.draw.clip;
        let FLogLayout {
            text,
            row,
            vertical,
            horizontal,
        } = layout;
        let mut clip = text;
        clip.clip(saved);
        if clip.width() <= 0 || clip.height() <= 0 {
            return;
        }
        ui.draw.set_clip(clip);
        let count = (text.height() / row + 2) as usize;
        let first = vertical.offset / row;
        let left = text.min.x - horizontal.offset;
        let mut top = text.min.y - vertical.offset % row;
        for message in self
            .lines
            .iter()
            .filter(|m| self.filter.allows(m))
            .skip(first as usize)
            .take(count)
        {
            let line = Rect::new(left, top, text.max.x, top + row);
            ui.label(
                line,
                message.text(self.timestamps),
                Font::LOG,
                message.style.color(),
            );
            top += row;
        }
        ui.draw.set_clip(saved);
        vertical.paint(ui, cmd(Cmd::Track(false)));
        horizontal.paint(ui, cmd(Cmd::Track(true)));
    }

    /// Compose the log toolbar, scrollback and command line in a drawer or dock tab.
    pub fn paint<A: Copy + PartialEq>(
        &self,
        ui: &mut SCanvas<A>,
        r: Rect,
        commands: FLogCommands<A>,
        drawer: bool,
    ) {
        let saved = ui.draw.clip;
        let mut clip = r;
        clip.clip(saved);
        if clip.width() <= 0 || clip.height() <= 0 {
            return;
        }
        ui.draw.set_clip(clip);
        let cmd = commands.command;
        ui.hit(r, cmd(Cmd::Dismiss));
        ui.draw.rounded(r, Style::PANEL, 4);
        let inner = FMargin::symmetric(3, 3).inset(r);
        let toolbar = Rect::new(
            inner.min.x,
            inner.min.y + GAP,
            inner.max.x,
            inner.min.y + GAP + LINE,
        );
        let console = Rect::new(inner.min.x, inner.max.y - LINE, inner.max.x, inner.max.y);
        let body = Rect::new(inner.min.x, toolbar.max.y + GAP, inner.max.x, console.min.y);
        self.toolbar(ui, toolbar, cmd, drawer);
        if body.height() > 0 {
            ui.draw.rounded(body, Style::RECESSED, 3);
            self.messages(ui, self.arrange(r, ui.transform), cmd);
        }
        self.console(ui, console, &commands);
        self.popup(ui, r, &commands);
        ui.draw.set_clip(saved);
    }

    /// Generate menu checks directly from the filter that selected the displayed lines.
    fn entries<A: Copy>(&self, menu: Menu, c: &FLogCommands<A>) -> Vec<(&str, A, bool)> {
        let cmd = c.command;
        let mut rows = Vec::new();
        match menu {
            Menu::Filters => {
                for (kind, text) in [
                    (Kind::Normal, label("Logs", "Logs")),
                    (Kind::Command, label("Commands", "Commands")),
                    (Kind::Warning, label("Warnings", "Warnings")),
                    (Kind::Error, label("Errors", "Errors")),
                ] {
                    rows.push((
                        text,
                        cmd(Cmd::Severity(kind)),
                        !self.filter.hidden.contains(&kind),
                    ));
                }
                rows.push((
                    label("OutputLogFilterCategories", "Categories"),
                    cmd(Cmd::Menu(Menu::Categories)),
                    false,
                ));
                rows.push((label("ShowAll", "Show All"), cmd(Cmd::ShowAll), false));
            }
            Menu::Categories => {
                for (index, name) in self.categories().into_iter().enumerate() {
                    rows.push((
                        name,
                        cmd(Cmd::Category(index)),
                        !self.filter.excluded.contains(name),
                    ));
                }
            }
            Menu::Settings => {
                rows.push((
                    label("ShowTimestamps", "Show Timestamps"),
                    cmd(Cmd::Timestamps),
                    self.timestamps,
                ));
                rows.push((
                    label("ScrollToBottom", "Scroll to Bottom"),
                    cmd(Cmd::Bottom),
                    false,
                ));
                rows.push((
                    FText::by_key("OutputLog", "ClearLogLabel", "Clear Log"),
                    c.clear,
                    false,
                ));
            }
            Menu::History => {
                for (i, line) in self.history.iter().rev().enumerate() {
                    rows.push((line.as_str(), cmd(Cmd::History(i)), false));
                }
            }
        }
        rows
    }

    /// Place filter menus below the toolbar and command history above the input.
    fn popup<A: Copy + PartialEq>(&self, ui: &mut SCanvas<A>, area: Rect, c: &FLogCommands<A>) {
        let Some(menu) = self.menu else { return };
        let owner = if menu == Menu::Categories {
            Menu::Filters
        } else {
            menu
        };
        let Some(anchor) = ui.anchor((c.command)(Cmd::Menu(owner))) else {
            return;
        };
        let rows = self.entries(menu, c);
        let above = menu == Menu::History;
        let room = if above {
            anchor.min.y - area.min.y
        } else {
            area.max.y - anchor.max.y
        };
        let capacity = ((room - 2 * GAP) / LINE).max(0) as usize;
        if capacity == 0 {
            return;
        }
        let width = rows
            .iter()
            .filter_map(|(name, _, _)| {
                ui.transform
                    .measure(name, Font::NORMAL)
                    .map(|m| m.0 + 2 * LINE)
            })
            .max()
            .unwrap_or(160)
            .clamp(160, 400)
            .min(area.width());
        let height = rows.len().clamp(1, capacity) as i32 * LINE + 2 * GAP;
        let left = anchor.min.x.min(area.max.x - width);
        let top = if above {
            anchor.min.y - height
        } else {
            anchor.max.y
        };
        let panel = Rect::new(left, top, left + width, top + height);
        ui.hit(panel, (c.command)(Cmd::Dismiss));
        ui.draw.rounded(panel, Style::OUTLINE, 4);
        ui.draw
            .rounded(FMargin::symmetric(1, 1).inset(panel), Style::DROPDOWN, 3);
        let slot = |i: i32| {
            Rect::new(
                left + GAP,
                top + GAP + i * LINE,
                left + width - GAP,
                top + GAP + (i + 1) * LINE,
            )
        };
        if rows.is_empty() {
            ui.label(
                slot(0),
                label("NoResults", "No items"),
                Font::NORMAL,
                slate::MUTED,
            );
        }
        let start = self.menu_start.min(rows.len().saturating_sub(capacity));
        for (i, (title, action, checked)) in rows.into_iter().skip(start).take(capacity).enumerate()
        {
            let mut r = slot(i as i32);
            ui.hit(r, action);
            if r.contains(ui.pointer) {
                ui.draw.rounded(r, Style::HOVER, 3);
            }
            if checked {
                ui.icon(
                    r.min.x + LINE / 2,
                    r.min.y + LINE / 2,
                    Icon::Check,
                    slate::FG,
                );
            }
            r.min.x += LINE;
            ui.label(r, title, Font::NORMAL, slate::FG);
        }
    }
}
