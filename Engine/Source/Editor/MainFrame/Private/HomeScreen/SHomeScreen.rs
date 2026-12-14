use slate_core::font::FSlateFontInfo as Font;
use slate_core::layout::{FMargin, SHorizontalBox, SVerticalBox, Slot};
use slate_core::{FText, Rect};
use std::path::{Path, PathBuf};

#[path = "HomeScreenSettings.rs"]
mod settings;
#[path = "HomeScreenWeb.rs"]
mod web;
use slate::{Icon, SCanvas};
use slate_core::style::FStyleColors as Style;
pub use web::EHomeResource;

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
pub enum EHomeSection {
    #[default]
    Home,
    News,
    GettingStarted,
    Samples,
    Projects,
    New,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum EHomeAction {
    Navigate(EHomeSection),
    Resource(EHomeResource),
    Startup,
    ChooseStartup(bool),
    Name,
    ClearName,
    Path,
    ClearPath,
    Accept,
    Dismiss,
}

use EHomeAction as Cmd;
use EHomeSection as Page;

/// Resolve text in the native home screen namespace.
fn text(key: &str, source: &'static str) -> &'static str {
    FText::by_key("SHomeScreen", key, source)
}

impl EHomeSection {
    const NAV: [Self; 4] = [Self::Home, Self::News, Self::GettingStarted, Self::Samples];

    /// Resolve a localized navigation label and its mounted vector brush.
    fn info(self) -> (&'static str, &'static str) {
        match self {
            Self::Home => (text("ProjectHomeHome", "Home"), "HomeScreen.Home"),
            Self::News => (text("ProjectHomeNews", "News"), "HomeScreen.News"),
            Self::GettingStarted => (
                text("ProjectHomeGettingStarted", "Getting Started"),
                "HomeScreen.Rocket",
            ),
            Self::Samples => (
                text("ProjectHomeSampleProjects", "Sample Projects"),
                "HomeScreen.Archive",
            ),
            Self::Projects => (
                text("ProjectHomeMyProjects", "My Projects"),
                "HomeScreen.FolderOpen",
            ),
            Self::New => (
                text("ProjectHomeCreateNewProject", "New Project"),
                "HomeScreen.PlusCircle",
            ),
        }
    }
}

#[derive(Default)]
pub struct SHomeScreen {
    pub active: bool,
    pub request: Option<PathBuf>,
    pub error: Option<String>,
    pub page: Page,
    pub name: slate::SSearchBox,
    pub path: slate::SSearchBox,
    pub last_project: bool,
    startup_open: bool,
    nav_scroll: i32,
    projects: Vec<PathBuf>,
    offset: usize,
}

impl SHomeScreen {
    /// Combine the open project with existing local descriptors from the editor history.
    pub fn load(&mut self, current: &Path, layers: &[ue_core::config::FConfigFile]) {
        self.load_history(Some(current), layers);
    }

    /// Include recent projects on startup even before opening a level.
    pub fn load_history(
        &mut self,
        current: Option<&Path>,
        layers: &[ue_core::config::FConfigFile],
    ) {
        self.projects.clear();
        self.projects.extend(current.map(Path::to_owned));
        self.offset = 0;
        let mut entries = Vec::new();
        for layer in layers {
            self.last_project = Self::auto_load(layer).unwrap_or(self.last_project);
            layer.apply_array(
                "/Script/UnrealEd.EditorSettings",
                "RecentlyOpenedProjectFiles",
                &mut entries,
            );
        }
        for entry in entries.into_iter().rev() {
            let Some(path) = Self::project_path(entry) else {
                continue;
            };
            if !self.projects.iter().any(|p| {
                p.to_string_lossy()
                    .replace('\\', "/")
                    .eq_ignore_ascii_case(&path.to_string_lossy().replace('\\', "/"))
            }) && path.is_file()
            {
                self.projects.push(path);
            }
        }
    }

    /// Resolve a recent project at activation time.
    pub fn project(&self, index: usize) -> Option<&Path> {
        self.projects.get(index).map(PathBuf::as_path)
    }

    /// Move the first visible row without scrolling the hidden level.
    pub fn scroll(&mut self, steps: f32, sidebar: bool) {
        if sidebar {
            self.nav_scroll =
                (self.nav_scroll - (steps.signum() as i32) * Self::ROW).clamp(0, Self::ROW * 12);
            return;
        }
        self.offset = self
            .offset
            .saturating_add_signed(-steps.signum() as isize)
            .min(self.projects.len().saturating_sub(1));
    }

    /// Resolve the most recent project directory for a blank content project.
    fn default_parent(&self) -> Option<&Path> {
        self.projects.first()?.parent()?.parent()
    }

    /// Handle navigation, project selection and persisted startup preferences.
    pub fn execute(&mut self, cmd: Cmd) -> Result<(), String> {
        let was_open = std::mem::take(&mut self.startup_open);
        self.error = None;
        match cmd {
            Cmd::Navigate(page) => {
                self.nav_scroll = 0;
                self.active = true;
                self.page = page;
                self.offset = 0;
                self.path.clear();
                self.name.clear();
                if page == Page::New {
                    if let Some(parent) = self.default_parent() {
                        let parent = parent.to_string_lossy().into_owned();
                        self.path.set_text(&parent);
                    }
                    self.name.focused = true;
                }
                self.browse(page).map_err(|e| format!("Navigate: {e}"))?;
            }
            Cmd::Resource(link) => {
                Self::launch_url(&link.url()).map_err(|e| format!("Open community link: {e}"))?
            }
            Cmd::Startup => self.startup_open = !was_open,
            Cmd::ChooseStartup(last) => self
                .set_startup(last)
                .map_err(|e| format!("Change startup option: {e}"))?,
            Cmd::Name | Cmd::ClearName => {
                if cmd == Cmd::ClearName {
                    self.name.clear();
                }
                self.name.focused = true;
            }
            Cmd::Path | Cmd::ClearPath => {
                if cmd == Cmd::ClearPath {
                    self.path.clear();
                }
                self.path.focused = true;
            }
            Cmd::Accept => {
                let path = Path::new(self.path.text().trim().trim_matches('"'));
                if self.page == Page::New {
                    self.request = Some(
                        game_project_generation::GameProjectUtils::create_project(
                            path,
                            self.name.text().trim(),
                        )
                        .map_err(|e| format!("Create project: {e}"))?,
                    );
                } else if self.page == Page::Projects {
                    if !path.is_absolute()
                        || !path
                            .extension()
                            .is_some_and(|v| v.eq_ignore_ascii_case("uproject"))
                        || !path.is_file()
                    {
                        return Err("Choose an existing .uproject file.".into());
                    }
                    self.request = Some(path.to_owned());
                }
            }
            Cmd::Dismiss => {}
        }
        Ok(())
    }

    /// Give the open selector and project forms the first Escape key.
    pub fn escape(&mut self) -> bool {
        if std::mem::take(&mut self.startup_open) {
            return true;
        }
        if self.page != Page::Home {
            self.page = Page::Home;
            self.path.commit();
            self.name.commit();
            self.error = None;
            return true;
        }
        false
    }

    /// Keep text editing and field traversal inside the home tab.
    pub fn key(&mut self, key: usize) {
        if key == 9 && self.page == Page::New {
            self.name.focused = !self.name.focused;
            self.path.focused = !self.name.focused;
        } else if self.name.focused {
            self.name.key(key);
        } else if self.path.focused {
            self.path.key(key);
        }
    }

    const NORMAL: Font = Font {
        points: 12,
        ..Font::NORMAL
    };
    const BOLD: Font = Font {
        points: 12,
        ..Font::NORMAL_BOLD
    };
    const BUTTON: Font = Font {
        points: 11,
        ..Font::NORMAL
    };
    const ROW: i32 = 28;

    /// Arrange the native auto-width sidebar and the remaining project area.
    pub fn paint<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        bounds: Rect,
        open: fn(usize) -> A,
        action: fn(Cmd) -> A,
    ) {
        let previous = ui.draw.clip;
        ui.draw.set_clip(bounds);
        ui.draw.fill(bounds, 0x101014);
        ui.hit(bounds, action(Cmd::Dismiss));
        let social = 5 * (20 + 2 * 4 + 2 * 4) + 2 * 46;
        let combo_width = [true, false]
            .into_iter()
            .map(|last| {
                ui.transform
                    .measure(Self::startup_label(last), Self::NORMAL)
                    .map_or(0, |m| m.0)
                    + 2 * 12
                    + 16
                    + 2 * 16
            })
            .max()
            .unwrap_or_default();
        let width = (social.max(combo_width) + 2 * 8).min(bounds.width());
        let columns =
            SHorizontalBox::on_arrange_children(bounds, &[Slot::auto(width, 0), Slot::fill(1)]);
        ui.draw.fill(columns[0], slate::PANEL);
        self.sidebar(ui, columns[0], action);
        ui.draw.set_clip(columns[1]);
        let content = SHorizontalBox::on_arrange_children(
            columns[1],
            &[Slot::fill(1), Slot::fill(6), Slot::fill(1)],
        )[1];
        if self.page == Page::New || self.page == Page::Projects {
            self.dialog(ui, content, action);
        }
        if self.page != Page::New {
            let mut list = content;
            if self.page == Page::Projects {
                list.min.y += 4 * Self::ROW;
            }
            self.recent(ui, list, open);
        }
        if let Some(error) = &self.error {
            ui.label(
                Rect::new(
                    content.min.x,
                    content.min.y,
                    content.max.x,
                    content.min.y + Self::ROW,
                ),
                error,
                Font::NORMAL,
                Style::WARNING,
            );
        }
        ui.draw.set_clip(previous);
    }

    /// Match the sidebar icon and text alignment for both button styles.
    fn link<A: Copy>(
        ui: &mut SCanvas<A>,
        row: Rect,
        info: (&str, &'static str),
        action: A,
        primary: bool,
        selected: bool,
    ) {
        if row.height() <= 0 {
            return;
        }
        let (label, key) = info;
        let button = matches!(key, "HomeScreen.FolderOpen" | "HomeScreen.PlusCircle");
        let font = if button { Self::BUTTON } else { Self::NORMAL };
        let size = if button { 16 } else { 20 };
        let hovered = row.contains(ui.pointer);
        let color = if primary {
            0x000000
        } else if selected || button || hovered {
            0xffffff
        } else {
            Style::FOREGROUND
        };
        ui.hit(row, action);
        if primary || selected || hovered || button {
            ui.draw.rounded(
                row,
                if primary {
                    Style::ACCENT_BLUE
                } else if hovered {
                    Style::HOVER
                } else {
                    Style::OUTLINE
                },
                4,
            );
        }
        let width = ui.transform.measure(label, font).map_or(0, |m| m.0) + size + 8;
        let left = row.min.x
            + if button {
                ((row.width() - width) / 2).max(0)
            } else {
                8
            };
        let mid = row.min.y + row.height() / 2;
        let slot = Rect::new(left, mid - size / 2, left + size, mid + size / 2);
        let icon = Icon::Class(key);
        ui.captioned_icon(slot, icon, color, label);
        ui.label(
            Rect::new(slot.max.x + 8, row.min.y, row.max.x, row.max.y),
            label,
            font,
            color,
        );
    }

    /// Allocate logo, primary commands, section links, resource links and startup selector.
    fn sidebar<A: Copy>(&self, ui: &mut SCanvas<A>, panel: Rect, action: fn(Cmd) -> A) {
        let outer = FMargin::symmetric(8, 8).inset(panel);
        let heading = text("ResourceAndCommunity", "Resources & Community");
        let height = ui
            .transform
            .measure(heading, Self::BOLD)
            .map_or(20, |m| m.1);
        let content =
            120 + 2 * 32 + 2 * Self::ROW + 8 + 2 * 16 + 4 * Self::ROW + height + 4 + 5 * Self::ROW;
        let footer = height + 8 + 32 + 36;
        let available = (outer.height() - footer).max(0);
        let scroll = self.nav_scroll.min((content - available).max(0));
        let mut top = outer.min.y - scroll;
        let bottom = outer.min.y + available;
        let row = |y, h| Rect::new(outer.min.x, y, outer.max.x, y + h);
        ui.draw.set_clip(row(outer.min.y, available));
        let mut image = Slot::auto(99, 120);
        image.horizontal = slate_core::layout::Align::Center;
        if std::env::var_os("UE_ENGINE_DIR").is_some_and(|v| !v.is_empty())
            && let Some(brush) = slate_core::app_style::FAppStyle::brush("HomeScreen.UnrealLogo")
        {
            let rect = image.arrange(row(top + 32, 120));
            ui.draw.elements.push((
                ui.draw.clip,
                slate_core::FSlateDrawElement::Brush(rect, brush, 0xffffff),
            ));
        }
        top += 120 + 2 * 32;
        let inset = FMargin::symmetric(8, 0);
        for page in [Page::New, Page::Projects] {
            Self::link(
                ui,
                inset.inset(row(top, Self::ROW)),
                page.info(),
                action(Cmd::Navigate(page)),
                page == Page::New,
                false,
            );
            top += Self::ROW + if page == Page::New { 8 } else { 16 };
        }
        for page in Page::NAV {
            Self::link(
                ui,
                inset.inset(row(top, Self::ROW)),
                page.info(),
                action(Cmd::Navigate(page)),
                false,
                self.page == page,
            );
            top += Self::ROW;
        }
        top += 16;
        ui.label(inset.inset(row(top, height)), heading, Self::BOLD, 0xffffff);
        top += height + 4;
        for link in EHomeResource::ENTRIES {
            Self::link(
                ui,
                inset.inset(row(top, Self::ROW)),
                link.info(),
                action(Cmd::Resource(link)),
                false,
                false,
            );
            top += Self::ROW;
        }
        ui.draw.set_clip(panel);
        let inset = FMargin::symmetric(16, 0);
        ui.label(
            inset.inset(row(bottom, height)),
            text("ProjectHomeLoad", "Load on Startup"),
            Self::NORMAL,
            slate::FG,
        );
        self.startup_combo(ui, inset.inset(row(bottom + height + 8, 32)), action);
    }

    /// Resolve the compact combo caption separately from its expanded entries.
    fn startup_label(last: bool) -> &'static str {
        if last {
            text("HomeScreenComboMostRecentProject", "Most Recent Project")
        } else {
            text("HomeScreenComboHomePanel", "Home Panel")
        }
    }

    /// Keep the selected preference visible while arranging the choice list above its owner.
    fn startup_combo<A: Copy>(&self, ui: &mut SCanvas<A>, row: Rect, action: fn(Cmd) -> A) {
        ui.hit(row, action(Cmd::Startup));
        ui.draw
            .rounded(row, Style::blend(0xffffff, slate::PANEL, 0.35), 6);
        ui.draw.rounded(
            FMargin::symmetric(1, 1).inset(row),
            Style::blend(0xffffff, slate::PANEL, 0.05),
            5,
        );
        let mut caption = FMargin::symmetric(12, 0).inset(row);
        let mut arrow = caption;
        arrow.min.x = arrow.max.x - 16;
        caption.max.x = arrow.min.x;
        let label = Self::startup_label(self.last_project);
        ui.label(caption, label, Self::NORMAL, slate::FG);
        ui.captioned_icon(arrow, Icon::Chevron, slate::FG, label);
        if !self.startup_open {
            return;
        }
        let mut slot = row;
        let step = Self::ROW + 2 * 8;
        for (last, title) in [
            (
                true,
                text("HomeScreenMostRecentProject", "Most Recent Project"),
            ),
            (false, text("HomeScreenHomePanel", "Home Panel")),
        ] {
            slot.max.y = slot.min.y;
            slot.min.y -= step;
            ui.hit(slot, action(Cmd::ChooseStartup(last)));
            ui.draw.fill(
                slot,
                if slot.contains(ui.pointer) {
                    Style::INPUT
                } else {
                    Style::DROPDOWN
                },
            );
            if last == self.last_project {
                ui.icon(
                    slot.min.x + 16,
                    slot.min.y + step / 2,
                    Icon::Check,
                    slate::FG,
                );
            }
            ui.label(
                FMargin::symmetric(32, 0).inset(slot),
                title,
                Self::NORMAL,
                slate::FG,
            );
        }
    }

    /// Edit a native descriptor path or the directory and name for a new project.
    fn dialog<A: Copy>(&self, ui: &mut SCanvas<A>, bounds: Rect, action: fn(Cmd) -> A) {
        let new = self.page == Page::New;
        let title = self.page.info().0;
        let row = |n| {
            Rect::new(
                bounds.min.x,
                bounds.min.y + n * 40,
                bounds.max.x,
                bounds.min.y + n * 40 + Self::ROW,
            )
        };
        ui.label(row(1), title, Self::BOLD, slate::FG);
        let mut path = row(2);
        let mut accept = path;
        accept.min.x = accept.max.x - 144;
        if new {
            self.name.paint_console(
                ui,
                path,
                FText::by_key("GameProjectGeneration", "ProjectName", "Project Name"),
                action(Cmd::Name),
                action(Cmd::ClearName),
            );
            path = row(3);
            accept = row(4);
            accept.min.x = accept.max.x - 144;
        } else {
            path.max.x = accept.min.x - 8;
        }
        self.path.paint_console(
            ui,
            path,
            if new {
                "Project directory"
            } else {
                "Project.uproject"
            },
            action(Cmd::Path),
            action(Cmd::ClearPath),
        );
        let submit = if new {
            text("CreateProject", "Create Project")
        } else {
            FText::by_key(
                "UICommands.MainFrameActions",
                "OpenProject",
                "Open Project...",
            )
        };
        ui.button(accept, submit, action(Cmd::Accept), false);
    }

    /// Keep local projects accessible independently of network and browser availability.
    fn recent<A: Copy>(&self, ui: &mut SCanvas<A>, content: Rect, open: fn(usize) -> A) {
        let font = Self::NORMAL;
        let bounds = content;
        let previous = ui.draw.clip;
        ui.draw.set_clip(content);
        let heading = FText::localized("SHomeScreen", "RecentProjects", "Recent Projects");
        let bold = Font {
            points: 18,
            ..Font::NORMAL_BOLD
        };
        let mut header = Slot::auto(0, ui.transform.measure(heading, bold).map_or(28, |m| m.1));
        header.padding.top = 64;
        header.padding.bottom = 48;
        let sections = SVerticalBox::on_arrange_children(content, &[header, Slot::fill(1)]);
        ui.label(sections[0], heading, bold, 0xffffff);
        let area = sections[1];
        let line = ui.transform.measure(heading, font).map_or(20, |m| m.1);
        let count = (area.height() / (line * 2 + 24).max(1)).max(1) as usize;
        let start = self.offset.min(self.projects.len().saturating_sub(count));
        let visible = self.projects.len().saturating_sub(start).min(count);
        let rows =
            SVerticalBox::on_arrange_children(area, &vec![Slot::auto(0, line * 2 + 24); visible]);
        for (index, row) in (start..).zip(rows) {
            let path = &self.projects[index];
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let mut card = FMargin::symmetric(0, 4).inset(row);
            card.clip(bounds);
            ui.hit(card, open(index));
            ui.draw.rounded(
                card,
                if card.contains(ui.pointer) {
                    slate::HEADER
                } else {
                    slate::PANEL
                },
                16,
            );
            let text = SVerticalBox::on_arrange_children(
                FMargin::symmetric(16, 8).inset(card),
                &[Slot::fill(1), Slot::fill(1)],
            );
            ui.label(
                text[0],
                &name,
                Font {
                    points: 12,
                    ..Font::NORMAL_BOLD
                },
                0xffffff,
            );
            ui.label(text[1], &path.to_string_lossy(), Font::NORMAL, slate::FG);
        }
        ui.draw.set_clip(previous);
    }
}
