use crate::{
    AssetSort, BrowserAction as Command, BrowserMenu as Menu, FAssetView, SContentBrowser,
};
use slate::{FG, Icon, MUTED, SCanvas};
use slate_core::layout::{FMargin, SHorizontalBox, Slot};
use slate_core::{FText, Rect, font::FSlateFontInfo as Font, style::FStyleColors as Style};

pub(super) const TOOLBAR: i32 = 36;
pub(super) const BUTTON: i32 = 24;
pub(super) const GAP: i32 = 4;
pub(super) const FOOTER: i32 = 32;
const ICON: i32 = 16;

/// Resolve labels from the active editor localization resources.
pub(super) fn label(key: &str, source: &'static str) -> &'static str {
    FText::by_key("ContentBrowser", key, source)
}

/// Reserve space for the action icon and measured text with symmetric content padding.
fn action_width<A: Copy>(ui: &SCanvas<A>, title: &str) -> i32 {
    ui.transform.measure(title, Font::NORMAL).map_or_else(
        || title.chars().count() as i32 * Font::NORMAL.pixels() as i32,
        |m| m.0,
    ) + ICON
        + GAP
        + 2 * 12
}

/// Paint the enabled and read-only variants of the editor action button.
fn action_button<A: Copy>(
    ui: &mut SCanvas<A>,
    r: Rect,
    icon: Icon,
    title: &str,
    action: Option<A>,
) {
    ui.draw.rounded(r, Style::INPUT, 4);
    let inside = FMargin::symmetric(1, 1).inset(r);
    let hover = r.contains(ui.pointer) && action.is_some();
    ui.draw.rounded(
        inside,
        if hover {
            Style::HOVER
        } else {
            Style::SECONDARY
        },
        3,
    );
    if let Some(command) = action {
        ui.hit(r, command)
    }
    let fg = if action.is_some() { FG } else { MUTED };
    let mut slot = FMargin::symmetric(2 * GAP, 0).inset(r);
    slot.max.x = slot.min.x + BUTTON;
    let tint = if matches!(icon, Icon::Add) {
        Style::ACCENT_GREEN
    } else {
        fg
    };
    if slot.contains(ui.pointer) {
        ui.draw.rounded(slot, Style::INPUT, 4);
        ui.hover_icon(slot, icon, tint);
    }
    ui.icon(
        slot.min.x + BUTTON / 2,
        slot.min.y + slot.height() / 2,
        icon,
        tint,
    );
    ui.label(
        Rect::new(slot.max.x, r.min.y, r.max.x - GAP, r.max.y),
        title,
        Font::NORMAL,
        fg,
    );
}

/// Draw an icon with a trailing dropdown arrow in the compact filter row.
fn combo<A: Copy>(ui: &mut SCanvas<A>, bounds: Rect, icon: Icon, command: A, active: bool) {
    ui.tool(bounds, icon, "", command, active, true);
}

impl SContentBrowser {
    /// Arrange action groups, a stretching breadcrumb field and the trailing view commands.
    pub(super) fn toolbar<A: Copy + PartialEq>(
        &self,
        ui: &mut SCanvas<A>,
        view: &FAssetView<'_>,
        commands: &crate::BrowserCommands<A>,
    ) {
        let cmd = commands.browser;
        let r = self.asset_panel();
        let saved = ui.draw.clip;
        let mut clip = r;
        clip.clip(saved);
        if clip.width() <= 0 || clip.height() <= 0 {
            return;
        }
        ui.draw.set_clip(clip);
        let top = r.min.y + (TOOLBAR - BUTTON) / 2;
        let mut row = Rect::new(r.min.x + 3 + 5, top, r.max.x - 3, top + BUTTON);
        let mut right = |width: i32| {
            let last = row.max.x;
            row.max.x -= width + GAP;
            Rect::new(last - width, top, last, top + BUTTON)
        };
        let settings = right(BUTTON);
        let mut dock = None;
        if let Some(command) = commands.dock {
            let name = label("DockInLayout", "Dock in Layout");
            dock = Some((right(action_width(ui, name) - 2 * GAP), name, command));
        }
        let lock = right(BUTTON);
        let add = label("AddAssetButton", "Add");
        let import = FText::by_key("ContentBrowserAssetDataSource", "Import", "Import");
        let save = label("SaveAll", "Save All");
        let actions = [
            (Icon::Add, add, Some(Command::Menu(Menu::Add))),
            (Icon::Import, import, Some(Command::Menu(Menu::Import))),
            (Icon::SaveAll, save, None),
            (Icon::Fab, "Fab", Some(Command::Fab)),
        ];
        for (icon, name, command) in actions {
            let width = action_width(ui, name);
            if row.width() < width + 2 * BUTTON {
                break;
            }
            let button = Rect::new(row.min.x, top, row.min.x + width, top + BUTTON);
            action_button(ui, button, icon, name, command.map(cmd));
            row.min.x += width + GAP;
        }
        if row.width() > 0 {
            view.paths.trail(ui, row, commands.navigate, cmd)
        }
        ui.tool(
            lock,
            Icon::BrowserLock(view.config.locked),
            "",
            cmd(Command::Lock),
            false,
            false,
        );
        if let Some((slot, title, command)) = dock {
            ui.tool(slot, Icon::Layout, title, command, false, false);
        }
        ui.tool(
            settings,
            Icon::Settings,
            "",
            cmd(Command::Menu(Menu::Settings)),
            false,
            false,
        );
        let second = Rect::new(
            r.min.x + 3 + 5,
            r.min.y + TOOLBAR,
            r.max.x - 3,
            r.min.y + TOOLBAR + BUTTON,
        );
        let mut search = Slot::fill(1);
        search.padding = FMargin::symmetric(GAP, 0);
        let button = Slot::auto(BUTTON + ICON, BUTTON);
        let cells = SHorizontalBox::on_arrange_children(second, &[button, search, button]);
        let mut field = cells[1];
        field.max.x = field.max.x.min(field.min.x + 640);
        let mut sort = cells[2];
        sort.min.x = field.max.x + GAP;
        sort.max.x = sort.min.x + BUTTON + ICON;
        combo(
            ui,
            cells[0],
            Icon::Filter,
            cmd(Command::Menu(Menu::Filter)),
            view.config.class_filter.is_some(),
        );
        if field.width() > 0 {
            let hint = label("SearchBoxHint", "Search Assets");
            view.search.paint_filter(
                ui,
                field,
                hint,
                [
                    commands.search[0],
                    commands.search[1],
                    cmd(Command::Menu(Menu::History)),
                ],
            );
        }
        combo(
            ui,
            sort,
            Icon::BrowserSort(view.config.descending),
            cmd(Command::Menu(Menu::Sort)),
            view.config.sort != AssetSort::Registry,
        );
        ui.draw.set_clip(saved);
    }

    /// Build the current menu from live registry classes, browser history or child folders.
    pub(super) fn popup<A: Copy + PartialEq>(
        &self,
        ui: &mut SCanvas<A>,
        view: &FAssetView<'_>,
        commands: &crate::BrowserCommands<A>,
    ) {
        let config = view.config;
        let Some(menu) = config.popup else { return };
        let cmd = commands.browser;
        let anchor = ui
            .anchor(cmd(Command::Menu(menu)))
            .or_else(|| ui.anchor(cmd(Command::Menu(Menu::Add))));
        let Some(anchor) = anchor else { return };
        let mut entries = Vec::new();
        let mut push = |text: &str, action: Command, checked: bool| {
            entries.push((text.to_owned(), cmd(action), checked))
        };
        match menu {
            Menu::Add => {
                push(
                    label("NewFolder", "New Folder"),
                    Command::Menu(Menu::Folder),
                    false,
                );
                push(
                    label("Favorites", "Favorites"),
                    Command::Favorite,
                    config.favorites.contains(view.paths.prefix()),
                );
                push(
                    slate_core::FText::by_key(
                        "CollectionScriptingContainerSource",
                        "ProjectCollectionSource_Name",
                        "Collections",
                    ),
                    Command::SaveCollection,
                    false,
                );
                entries.push(("Basic Shapes".to_owned(), (commands.shapes)(true), false));
            }
            Menu::Settings => {
                push(
                    label("ToggleSourcesView_NewStyle", "Sources Panel"),
                    Command::Sources,
                    !self.view.sources_hidden,
                );
                push(
                    label("ShowFolders", "Show Folders"),
                    Command::Folders,
                    !config.hide_folders,
                );
                push(
                    label("Favorites", "Favorites"),
                    Command::Favorite,
                    config.favorites.contains(view.paths.prefix()),
                );
                push(label("Lock", "Lock"), Command::Lock, config.locked);
            }
            Menu::Filter => {
                push(
                    label("AllAssets", "All Assets"),
                    Command::Filter(None),
                    config.class_filter.is_none(),
                );
                for (i, class) in config.classes.iter().enumerate() {
                    push(
                        FText::class_name(class),
                        Command::Filter(Some(i)),
                        config.class_filter == Some(i),
                    );
                }
            }
            Menu::Sort => {
                for (value, title) in [
                    (AssetSort::Registry, "Default"),
                    (AssetSort::Name, "Name"),
                    (AssetSort::Type, "Type"),
                    (AssetSort::Path, "Path"),
                ] {
                    push(
                        label(title, title),
                        Command::Sort(value),
                        config.sort == value,
                    );
                }
                push(
                    label("Descending", "Descending"),
                    Command::Descending,
                    config.descending,
                );
            }
            Menu::Paths(i) => {
                for (n, name) in view.paths.subfolders(i) {
                    entries.push((
                        name.to_owned(),
                        (commands.navigate)(crate::PathAction::Visit(n)),
                        false,
                    ));
                }
            }
            Menu::History => {
                for (i, item) in config.history.iter().enumerate() {
                    push(item, Command::Search(i), false)
                }
            }
            Menu::Collections => push(
                label("SaveSearch", "Save Current Search"),
                Command::SaveCollection,
                false,
            ),
            Menu::Import | Menu::Folder => {}
        }
        let input = matches!(menu, Menu::Import | Menu::Folder);
        let width = (if input { 440 } else { 220 }).min(self.bounds.width().max(0));
        let height = if input {
            3 * BUTTON + 4 * GAP
        } else {
            entries.len().max(1) as i32 * BUTTON + 2 * GAP
        };
        let left = anchor
            .min
            .x
            .min(self.bounds.max.x - width)
            .max(self.bounds.min.x);
        let top = anchor
            .max
            .y
            .min(self.bounds.max.y - height)
            .max(self.bounds.min.y);
        let panel = Rect::new(
            left,
            top,
            left + width,
            (top + height).min(self.bounds.max.y),
        );
        let saved = ui.draw.clip;
        ui.draw.set_clip(panel);
        ui.hit(panel, cmd(Command::Dismiss));
        ui.draw.rounded(panel, Style::OUTLINE, 4);
        ui.draw
            .rounded(FMargin::symmetric(1, 1).inset(panel), Style::DROPDOWN, 3);
        let inner = FMargin::symmetric(GAP, GAP).inset(panel);
        let line = |n: i32| {
            Rect::new(
                inner.min.x,
                inner.min.y + n * BUTTON,
                inner.max.x,
                inner.min.y + (n + 1) * BUTTON,
            )
        };
        if input {
            let title = if menu == Menu::Folder {
                label("NewFolder", "New Folder")
            } else {
                "Import Unreal package (.uasset / .umap)"
            };
            ui.label(
                line(0),
                config.message.as_deref().unwrap_or(title),
                Font::NORMAL,
                FG,
            );
            config
                .input
                .paint_console(ui, line(1), title, cmd(Command::Edit), cmd(Command::Clear));
            ui.button(line(2), title, cmd(Command::Accept), false);
        } else if entries.is_empty() {
            ui.label(line(0), label("NoResults", "No items"), Font::NORMAL, MUTED);
        } else {
            for (n, (title, action, checked)) in entries.iter().skip(config.menu_scroll).enumerate()
            {
                let slot = line(n as i32);
                if slot.min.y >= inner.max.y {
                    break;
                }
                ui.hit(slot, *action);
                if slot.contains(ui.pointer) {
                    ui.draw.rounded(slot, Style::HOVER, 3);
                }
                if *checked {
                    ui.icon(
                        slot.min.x + BUTTON / 2,
                        slot.min.y + BUTTON / 2,
                        Icon::Check,
                        FG,
                    );
                }
                ui.label(
                    Rect::new(slot.min.x + BUTTON, slot.min.y, slot.max.x, slot.max.y),
                    title,
                    Font::NORMAL,
                    FG,
                );
            }
        }
        ui.draw.set_clip(saved);
    }
}
