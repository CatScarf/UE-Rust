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
            .take_while(move |(_, f)| f.depth > self.folders[parent].depth)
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
        self.folders
            .iter()
            .enumerate()
            .skip(1)
            .filter_map(|(i, f)| {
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

    /// Paint the selected path and clickable parent links in the toolbar.
    pub fn trail<A: Copy>(&self, ui: &mut SCanvas<A>, bounds: Rect, command: fn(PathAction) -> A) {
        let saved = ui.draw.clip;
        let mut clip = bounds;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        let (mut x, y) = (bounds.min.x, bounds.min.y);
        for step in [-1, 1] {
            let icon = Icon::History(step > 0);
            let slot = Rect::new(x, y, x + 30, y + 26);
            if self.history.available(step) {
                ui.tool(
                    slot,
                    icon,
                    "",
                    command(PathAction::History(step)),
                    false,
                    false,
                );
            } else {
                let tint = ui.icon_highlight(slot, icon, MUTED);
                ui.icon(x + slot.width() / 2, y + slot.height() / 2, icon, tint);
            }
            x += 31;
        }
        let mut links = Vec::new();
        let mut i = self.history.current();
        while let Some(f) = self.folders.get(i) {
            let width = 16 + 8 * f.name.chars().count() as i32;
            links.push((i, &f.name, width));
            if i == 0 {
                break;
            }
            i = f.parent;
        }
        let mut length = links.iter().map(|(_, _, w)| w + 14).sum::<i32>();
        while links.len() > 1 && x + length > bounds.max.x {
            if let Some((_, _, w)) = links.pop() {
                length -= w + 14;
            }
        }
        for (i, label, w) in links.into_iter().rev() {
            ui.button(
                Rect::new(x, y, x + w, y + 26),
                label,
                command(PathAction::Visit(i)),
                false,
            );
            x += w;
            if i != self.history.current() {
                ui.draw.text(x + 2, y + 18, "›", 16, MUTED);
                x += 14;
            }
        }
        ui.draw.set_clip(saved);
    }

    /// Draw the visible tree below its pinned root and bind expander hit regions.
    pub fn paint<A: Copy>(&self, ui: &mut SCanvas<A>, bounds: Rect, command: fn(PathAction) -> A) {
        let saved = ui.draw.clip;
        let mut clip = bounds;
        clip.clip(saved);
        ui.draw.set_clip(clip);
        let capacity = (bounds.height().max(0) / 23) as usize;
        let rows = self.rows();
        let first = self.offset(&rows, capacity);
        for (row, &i) in rows.iter().skip(first).take(capacity).enumerate() {
            let f = &self.folders[i];
            let y = bounds.min.y + 23 * row as i32;
            let x = bounds.min.x + 14 * (f.depth.min(6) as i32 - 1);
            let r = Rect::new(x, y, bounds.max.x, y + 23);
            let selected = i == self.history.current();
            ui.tool(
                Rect::new(x + 17, y, r.max.x, y + 23),
                Icon::BrowserFolder(f.children && self.expanded(i)),
                &f.name,
                command(PathAction::Visit(i)),
                selected,
                false,
            );
            if f.children {
                let cell = Rect::new(x, y, x + 17, y + 23);
                ui.hit(cell, command(PathAction::Expand(i)));
                let icon = Icon::TreeArrow(self.expanded(i));
                let tint = ui.icon_highlight(cell, icon, FG);
                ui.icon(x + cell.width() / 2, y + cell.height() / 2, icon, tint);
            }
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
