use crate::{
    BrowserAction as Command, BrowserMenu as Menu,
    menus::{BUTTON, GAP, label},
};
use slate_core::{font::FSlateFontInfo as Font, layout::FMargin, style::FStyleColors as Style};
pub(super) const ROW: i32 = 16;
const INDENT: i32 = 10;
use crate::history::FHistoryManager;
use slate::{FG, Icon, MUTED, SCanvas};
use slate_core::Rect;

#[derive(Clone, Copy, PartialEq)]
pub enum PathAction {
    Search,
    ClearSearch,
    Visit(usize),
    Expand(usize),
    History(isize),
    Scroll(i32, usize),
}

#[derive(Clone)]
struct Folder {
    prefix: String,
    name: String,
    parent: usize,
    depth: usize,
    expanded: bool,
    children: bool,
}

#[derive(Default, Clone)]
pub struct SPathView {
    folders: Vec<Folder>,
    history: FHistoryManager,
    order: Vec<usize>,
    first: usize,
    reveal: bool,
    pub search: slate::SSearchBox,
    matches: Option<Vec<bool>>,
    folded: std::collections::BTreeSet<usize>,
}

impl SPathView {
    /// Keep implementation packages in the registry without exposing them as content items.
    pub(super) fn visible_package(path: &str) -> bool {
        !path.split('/').any(|part| {
            part.eq_ignore_ascii_case("__ExternalActors__")
                || part.eq_ignore_ascii_case("__ExternalObjects__")
        })
    }

    /// Index each package directory once and preserve segment boundaries in lookups.
    pub fn new(assets: &[asset_registry::FAssetData]) -> Self {
        let mut paths = std::collections::BTreeSet::new();
        for asset in assets {
            if Self::visible_package(&asset.package_name)
                && let Some((folder, _)) = asset.package_name.rsplit_once('/')
                && let Some(relative) = folder.strip_prefix("/Game/")
            {
                let mut path = Vec::new();
                for part in relative.split('/').filter(|s| !s.is_empty()) {
                    path.push(part);
                    paths.insert(path.clone());
                }
            }
        }
        let mut folders = vec![Folder {
            prefix: String::new(),
            name: "Content".into(),
            parent: 0,
            depth: 0,
            expanded: true,
            children: !paths.is_empty(),
        }];
        let mut stack = vec![0];
        for path in paths {
            let depth = path.len();
            stack.truncate(depth);
            let parent = stack[depth - 1];
            folders[parent].children = true;
            stack.push(folders.len());
            folders.push(Folder {
                prefix: format!("/Game/{}/", path.join("/")),
                name: path[depth - 1].to_owned(),
                parent,
                depth,
                expanded: false,
                children: false,
            });
        }
        Self {
            order: (1..folders.len()).collect(),
            folders,
            ..Self::default()
        }
    }

    /// Reveal the containing folder and record the same history as a manual path visit.
    pub fn sync_to_package(&mut self, package: &str) -> Result<(), String> {
        let (folder, _) = package
            .rsplit_once('/')
            .ok_or_else(|| format!("Missing folder in {package}"))?;
        let i = if folder == "/Game" {
            0
        } else {
            self.folders
                .iter()
                .position(|f| f.prefix.strip_suffix('/') == Some(folder))
                .ok_or_else(|| format!("No browser path for {package}"))?
        };
        self.search.clear();
        self.filter_updated();
        if !self.apply(PathAction::Visit(i)) {
            return Err(format!("Cannot reveal folder {folder}"));
        }
        Ok(())
    }

    /// Enumerate immediate children even when the corresponding tree branch is collapsed.
    pub fn children(&self) -> impl Iterator<Item = usize> + '_ {
        let parent = self.history.current();
        self.folders
            .iter()
            .enumerate()
            .skip(parent + 1)
            .filter_map(move |(i, f)| (f.parent == parent).then_some(i))
    }

    /// Return the active recursive package filter.
    pub fn prefix(&self) -> &str {
        self.folders
            .get(self.history.current())
            .map_or("", |f| f.prefix.as_str())
    }

    /// Keep asset and path filter text independent when changing the active folder.
    pub fn asset_hint(&self) -> String {
        let label = |key, source| slate_core::FText::localized("ContentBrowser", key, source);
        match self.folders.get(self.history.current()) {
            Some(folder) => format!(
                "{} {}",
                label("SearchBoxPartialHint", "Search"),
                folder.name
            ),
            None => label("SearchBoxHint", "Search Assets").to_owned(),
        }
    }

    /// Evaluate the virtual path and display name once per edit and reveal matching ancestors.
    pub fn filter_updated(&mut self) {
        self.folded.clear();
        self.first = 0;
        let query = self.search.text().to_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        if terms.is_empty() {
            self.matches = None;
            self.reveal = true;
            return;
        }
        self.reveal = false;
        let mut visible = vec![false; self.folders.len()];
        for (i, f) in self.folders.iter().enumerate().rev() {
            if !visible[i] {
                visible[i] = [&f.name, &f.prefix].iter().any(|value| {
                    let lower = value.to_lowercase();
                    terms.iter().all(|t| lower.contains(t))
                });
            }
            if visible[i] {
                visible[f.parent] = true;
            }
        }
        self.matches = Some(visible);
    }

    /// Preserve the unfiltered tree's expansion state across searches.
    fn expanded(&self, i: usize) -> bool {
        if self.matches.is_some() {
            !self.folded.contains(&i)
        } else {
            self.folders[i].expanded
        }
    }

    /// Skip the descendants of collapsed rows in depth-first order.
    fn rows(&self) -> Vec<usize> {
        let mut limit = usize::MAX;
        self.order
            .iter()
            .filter_map(|&i| {
                let f = &self.folders[i];
                if f.depth > limit || self.matches.as_ref().is_some_and(|m| !m[i]) {
                    return None;
                }
                limit = if self.expanded(i) {
                    usize::MAX
                } else {
                    f.depth
                };
                Some(i)
            })
            .collect()
    }

    /// Scroll only as far as needed to keep a newly selected row on screen.
    fn offset(&self, rows: &[usize], capacity: usize) -> usize {
        let start = self.first.min(rows.len().saturating_sub(capacity));
        if self.reveal
            && let Some(i) = rows.iter().position(|&i| i == self.history.current())
        {
            return start.clamp((i + 1).saturating_sub(capacity.max(1)), i);
        }
        start
    }

    /// Update path history, reveal its ancestors and report a change of source.
    pub fn apply(&mut self, action: PathAction) -> bool {
        match action {
            PathAction::Search | PathAction::ClearSearch => {
                self.search.focused = true;
                if action == PathAction::ClearSearch {
                    self.search.clear();
                    self.filter_updated();
                }
                return false;
            }
            PathAction::Scroll(n, capacity) => {
                let rows = self.rows();
                let end = rows.len().saturating_sub(capacity);
                self.first = self
                    .offset(&rows, capacity)
                    .saturating_add_signed(n as isize)
                    .min(end);
                self.reveal = false;
                return false;
            }
            PathAction::Expand(i) => {
                if self.matches.is_some() {
                    if !self.folded.remove(&i) {
                        self.folded.insert(i);
                    }
                } else if let Some(f) = self.folders.get_mut(i) {
                    f.expanded = !f.expanded;
                }
                self.first = self.first.min(self.rows().len().saturating_sub(1));
                return false;
            }
            PathAction::Visit(i) if i < self.folders.len() => self.history.add(i),
            PathAction::History(step) if self.history.available(step) => self.history.step(step),
            _ => return false,
        }
        let selected = self.history.current();
        let mut index = selected;
        while index != 0 {
            self.folders[index].expanded = true;
            index = self.folders[index].parent;
        }
        self.reveal = true;
        if selected == 0 {
            self.first = 0;
        }
        true
    }

    /// Resolve a path command to the same virtual directory used by the package filter.
    pub fn destination(&self, action: PathAction) -> Option<(&str, &str)> {
        let index = match action {
            PathAction::History(step) => self.history.destination(step)?,
            PathAction::Visit(i) | PathAction::Expand(i) => i,
            _ => return None,
        };
        let folder = self.folders.get(index)?;
        let path = if folder.prefix.is_empty() {
            "/Game"
        } else {
            folder.prefix.trim_end_matches('/')
        };
        Some((&folder.name, path))
    }

    /// Return the current virtual folder without exposing the history cursor.
    pub fn current(&self) -> usize {
        self.history.current()
    }

    /// Return a display name for a registry folder.
    pub fn name(&self, i: usize) -> &str {
        if i == 0 {
            slate_core::FText::by_key(
                "ContentBrowserAssetDataUtils",
                "GameFolderDisplayName",
                "Content",
            )
        } else {
            self.folders.get(i).map_or("", |f| f.name.as_str())
        }
    }

    /// Resolve a saved favorite or collection independent of its display order.
    pub fn find(&self, path: &str) -> Option<usize> {
        self.folders.iter().position(|f| f.prefix == path)
    }

    /// List direct descendants for the breadcrumb pickers.
    pub fn subfolders(&self, parent: usize) -> impl Iterator<Item = (usize, &str)> {
        self.folders
            .iter()
            .enumerate()
            .skip(1)
            .filter(move |(_, f)| f.parent == parent)
            .map(|(i, f)| (i, f.name.as_str()))
    }

    /// Register a newly created empty directory while keeping older navigation identities stable.
    pub fn add_folder(&mut self, parent: usize, name: &str) -> usize {
        let prefix = if parent == 0 {
            format!("/Game/{name}/")
        } else {
            format!("{}{name}/", self.folders[parent].prefix)
        };
        if let Some(i) = self.find(&prefix) {
            return i;
        }
        let index = self.folders.len();
        let depth = self.folders[parent].depth + 1;
        self.folders[parent].children = true;
        let end = if parent == 0 {
            self.order.len()
        } else {
            let start = self
                .order
                .iter()
                .position(|&i| i == parent)
                .map_or(self.order.len(), |i| i + 1);
            start
                + self.order[start..]
                    .iter()
                    .take_while(|&&i| self.folders[i].depth > self.folders[parent].depth)
                    .count()
        };
        self.order.insert(end, index);
        self.folders.push(Folder {
            prefix,
            parent,
            depth,
            name: name.into(),
            expanded: false,
            children: false,
        });
        self.filter_updated();
        index
    }

    /// Use measured crumbs and discard ancestors first when the available width shrinks.
    pub fn trail<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        bounds: Rect,
        navigate: fn(PathAction) -> A,
        command: fn(Command) -> A,
    ) {
        let saved = ui.draw.clip;
        let mut clip = bounds;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        let mut x = bounds.min.x;
        let y = bounds.min.y;
        for step in [-1, 1] {
            let icon = Icon::History(step > 0);
            let slot = Rect::new(x, y, x + BUTTON, bounds.max.y);
            if self.history.available(step) {
                ui.tool(
                    slot,
                    icon,
                    "",
                    navigate(PathAction::History(step)),
                    false,
                    false,
                );
            } else {
                let tint = ui.icon_highlight(slot, icon, MUTED);
                ui.icon(x + BUTTON / 2, y + BUTTON / 2, icon, tint);
            }
            x += BUTTON + GAP;
        }
        let bar = Rect::new(x, y, bounds.max.x, bounds.max.y);
        if bar.width() >= BUTTON {
            ui.draw.rounded(bar, Style::SECONDARY, 3);
            ui.draw
                .rounded(FMargin::symmetric(1, 1).inset(bar), Style::INPUT, 2);
            let pick = Rect::new(bar.max.x - BUTTON, y, bar.max.x, bar.max.y);
            ui.tool(
                pick,
                Icon::Chevron,
                "",
                command(Command::Menu(Menu::Paths(self.current()))),
                false,
                false,
            );
            let mut chain = vec![];
            let mut index = self.current();
            loop {
                chain.push((index, self.name(index)));
                if index == 0 {
                    break;
                }
                index = self.folders[index].parent;
            }
            chain.push((0, Self::all_label()));
            let mut width = 0;
            let mut crumbs = Vec::new();
            for (id, name) in chain {
                let text = ui.transform.measure(name, Font::NORMAL).map_or(0, |m| m.0);
                let item = text + 2 * GAP + 16;
                if width + item > bar.width() - BUTTON - 2 * GAP {
                    break;
                }
                crumbs.push((id, name, item));
                width += item;
            }
            x += 2 * GAP;
            for (id, name, w) in crumbs.into_iter().rev() {
                let title = Rect::new(x, y, x + w - 16, bar.max.y);
                ui.hit(title, navigate(PathAction::Visit(id)));
                if title.contains(ui.pointer) {
                    ui.draw.rounded(title, Style::HOVER, 3);
                }
                ui.label(
                    FMargin::symmetric(GAP, 0).inset(title),
                    name,
                    Font::NORMAL,
                    FG,
                );
                let cell = Rect::new(title.max.x, y, x + w, bar.max.y);
                ui.hit(cell, command(Command::Menu(Menu::Paths(id))));
                let tint = ui.icon_highlight(cell, Icon::Crumb, FG);
                ui.icon(cell.min.x + 8, y + BUTTON / 2, Icon::Crumb, tint);
                x += w;
            }
        }
        ui.draw.set_clip(saved);
    }

    /// Read the virtual root label from the Content Browser data source.
    fn all_label() -> &'static str {
        slate_core::FText::by_key("ContentBrowserDataSource", "AllFolderDisplayName", "All")
    }

    /// Draw one expandable source group with its own search affordance.
    fn group<A: Copy>(
        ui: &mut SCanvas<A>,
        area: Rect,
        title: &str,
        open: bool,
        action: A,
        search: A,
        bold: bool,
    ) {
        ui.hit(area, action);
        ui.draw.fill(area, slate::PANEL);
        let mid = area.min.y + area.height() / 2;
        let cell = Rect::new(
            area.min.x + GAP,
            mid - BUTTON / 2,
            area.min.x + GAP + BUTTON,
            mid + BUTTON / 2,
        );
        ui.captioned_icon(cell, Icon::TreeArrow(open), FG, title);
        ui.label(
            Rect::new(cell.max.x, area.min.y, area.max.x - 2 * BUTTON, area.max.y),
            title,
            if bold {
                Font::NORMAL_BOLD
            } else {
                Font::NORMAL
            },
            FG,
        );
        let button = Rect::new(
            area.max.x - BUTTON - GAP,
            mid - BUTTON / 2,
            area.max.x - GAP,
            mid + BUTTON / 2,
        );
        ui.tool(button, Icon::Search, "", search, false, false);
    }

    /// Split the sources panel into independently expandable favorites, project and collections.
    pub(super) fn sources<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        bounds: Rect,
        view: &crate::FAssetView<'_>,
        commands: &crate::BrowserCommands<A>,
    ) {
        let saved = ui.draw.clip;
        let mut clip = bounds;
        clip.clip(saved);
        if clip.width() <= 0 || clip.height() <= 0 {
            return;
        }
        ui.draw.set_clip(clip);
        let cfg = view.config;
        let cmd = commands.browser;
        let nav = commands.navigate;
        let left = bounds.min.x;
        let right = bounds.max.x;
        let mut top = bounds.min.y;
        let header = BUTTON + 2 * GAP;
        let band = |y| Rect::new(left, y, right, y + header);
        let search = nav(PathAction::Search);
        ui.draw.fill(bounds, Style::RECESSED);
        Self::group(
            ui,
            band(top),
            label("Favorites", "Favorites"),
            cfg.favorites_open,
            cmd(Command::Favorites),
            search,
            false,
        );
        top += header + 2;
        if cfg.favorites_open {
            for path in &cfg.favorites {
                if top + 2 * header + ROW > bounds.max.y {
                    break;
                }
                if let Some(id) = self.find(path) {
                    self.source_row(ui, Rect::new(left, top, right, top + ROW), id, 0, nav);
                    top += ROW;
                }
            }
        }
        if self.search.focused || !self.search.text().is_empty() {
            self.search.paint(
                ui,
                FMargin::symmetric(GAP, GAP).inset(band(top)),
                label("SearchPathsHint", "Search Paths"),
                search,
                nav(PathAction::ClearSearch),
            );
        } else {
            Self::group(
                ui,
                band(top),
                view.project,
                !cfg.project_closed,
                cmd(Command::Project),
                search,
                true,
            );
        }
        top += header;
        let count = if cfg.collections_open {
            cfg.collections
                .len()
                .min(((bounds.max.y - top - header).max(0) / ROW) as usize)
        } else {
            0
        };
        let bottom = bounds.max.y - header - count as i32 * ROW;
        let collections = band(bottom);
        Self::group(
            ui,
            collections,
            slate_core::FText::by_key(
                "CollectionScriptingContainerSource",
                "ProjectCollectionSource_Name",
                "Collections",
            ),
            cfg.collections_open,
            cmd(Command::Collections),
            cmd(Command::Menu(Menu::Collections)),
            false,
        );
        ui.tool(
            Rect::new(
                right - 2 * BUTTON - 2 * GAP,
                bottom + GAP,
                right - BUTTON - 2 * GAP,
                bottom + GAP + BUTTON,
            ),
            Icon::AddCircle,
            "",
            cmd(Command::SaveCollection),
            false,
            false,
        );
        for (n, (path, query, class)) in cfg.collections.iter().take(count).enumerate() {
            let y = bottom + header + n as i32 * ROW;
            let class = class
                .and_then(|i| cfg.classes.get(i))
                .map_or("", String::as_str);
            let name = format!(
                "{} {query} {class}",
                if path.is_empty() { self.name(0) } else { path }
            );
            ui.tool(
                Rect::new(left, y, right, y + ROW),
                Icon::Folder,
                name.trim(),
                cmd(Command::Collection(n)),
                false,
                false,
            );
        }
        if !cfg.project_closed && bottom > top {
            let mut tree = Rect::new(left, top, right, bottom);
            tree.clip(clip);
            ui.draw.set_clip(tree);
            for (depth, title, closed, action) in [
                (0, Self::all_label(), cfg.all_closed, Command::All),
                (1, self.name(0), cfg.content_closed, Command::Content),
            ] {
                let x = left + depth * INDENT;
                let arrow = Rect::new(x, top, x + INDENT, top + ROW);
                ui.hit(arrow, cmd(action));
                ui.captioned_icon(arrow, Icon::TreeArrow(!closed), FG, title);
                ui.tool(
                    Rect::new(arrow.max.x, top, right, top + ROW),
                    Icon::BrowserFolder(!closed),
                    title,
                    nav(PathAction::Visit(0)),
                    false,
                    false,
                );
                top += ROW;
                if closed {
                    break;
                }
            }
            if !cfg.all_closed && !cfg.content_closed && top < bottom {
                self.paint(ui, Rect::new(left + 2 * INDENT, top, right, bottom), nav);
            }
        }
        ui.draw.set_clip(saved);
    }

    /// Bind a path icon and its expander without making the entire row toggle children.
    fn source_row<A: Copy>(
        &self,
        ui: &mut SCanvas<A>,
        row: Rect,
        id: usize,
        depth: i32,
        command: fn(PathAction) -> A,
    ) {
        let x = row.min.x + INDENT * depth;
        let f = &self.folders[id];
        let arrow = Rect::new(x, row.min.y, x + INDENT, row.max.y);
        if f.children {
            ui.hit(arrow, command(PathAction::Expand(id)));
            ui.captioned_icon(arrow, Icon::TreeArrow(self.expanded(id)), FG, self.name(id));
        }
        let cell = Rect::new(arrow.max.x, row.min.y, row.max.x, row.max.y);
        ui.hit(cell, command(PathAction::Visit(id)));
        if id == self.current() || cell.contains(ui.pointer) {
            ui.draw.rounded(
                cell,
                if id == self.current() {
                    Style::SELECT
                } else {
                    Style::HOVER
                },
                3,
            );
        }
        let image = Rect::new(cell.min.x, cell.min.y, cell.min.x + ROW, cell.max.y);
        let icon = Icon::BrowserFolder(f.children && self.expanded(id));
        if image.contains(ui.pointer) {
            ui.draw.rounded(image, Style::HOVER, 4);
            ui.hover_icon(image, icon, Style::ACCENT_FOLDER);
        }
        ui.icon(
            image.min.x + ROW / 2,
            image.min.y + ROW / 2,
            icon,
            Style::ACCENT_FOLDER,
        );
        ui.label(
            Rect::new(image.max.x + GAP, row.min.y, row.max.x, row.max.y),
            self.name(id),
            Font::NORMAL,
            FG,
        );
    }

    /// Bind only the visible source paths below the pinned virtual roots.
    fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, bounds: Rect, command: fn(PathAction) -> A) {
        let saved = ui.draw.clip;
        let mut clip = bounds;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        let capacity = (bounds.height().max(0) / ROW) as usize;
        let rows = self.rows();
        let first = self.offset(&rows, capacity);
        for (row, &i) in rows.iter().skip(first).take(capacity).enumerate() {
            let y = bounds.min.y + ROW * row as i32;
            self.source_row(
                ui,
                Rect::new(bounds.min.x, y, bounds.max.x, y + ROW),
                i,
                self.folders[i].depth as i32 - 1,
                command,
            );
        }
        if capacity > 0 && rows.len() > capacity {
            let scale = bounds.height() as f32 / rows.len() as f32;
            let y = bounds.min.y + (first as f32 * scale) as i32;
            ui.draw.rounded(
                Rect::new(
                    bounds.max.x - 4,
                    y,
                    bounds.max.x,
                    y + (capacity as f32 * scale).ceil() as i32,
                ),
                MUTED,
                2,
            );
        }
        ui.draw.set_clip(saved);
    }
}
