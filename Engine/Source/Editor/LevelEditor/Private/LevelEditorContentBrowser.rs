use super::SLevelEditor;
use content_browser::{BrowserAction as Command, BrowserMenu as Menu, PathAction};
use std::{
    fs,
    path::{Path, PathBuf},
};

impl SLevelEditor {
    /// Apply a browser command to the active drawer or dock without changing the other view.
    pub(super) fn browser_command(&mut self, command: Command) {
        let browser = &mut self.browser;
        let config = &mut browser.config;
        let previous = config.popup.take();
        config.message = None;
        config.menu_scroll = 0;
        match command {
            Command::Menu(menu) => {
                if previous != Some(menu) {
                    config.popup = Some(menu);
                    if matches!(menu, Menu::Import | Menu::Folder) {
                        config.input.clear();
                        config.input.focused = true;
                    }
                }
            }
            Command::Edit | Command::Clear => {
                config.popup = previous;
                if command == Command::Clear {
                    config.input.clear();
                }
                config.input.focused = true;
            }
            Command::Accept => {
                let input = config.input.text().trim().trim_matches('"').to_owned();
                let result = match previous {
                    Some(Menu::Folder) => self.create_content_folder(&input),
                    Some(Menu::Import) => self.import_package(Path::new(&input)),
                    _ => return,
                };
                if let Err(e) = result {
                    let config = &mut self.browser.config;
                    config.popup = previous;
                    config.message = Some(e);
                    config.input.focused = true;
                }
            }
            Command::Lock => config.locked = !config.locked,
            Command::Sources => browser.view.sources_hidden = !browser.view.sources_hidden,
            Command::Favorite => {
                let path = browser.paths.prefix();
                if !config.favorites.remove(path) {
                    config.favorites.insert(path.to_owned());
                    config.favorites_open = true;
                }
            }
            Command::Favorites => config.favorites_open = !config.favorites_open,
            Command::Collections => config.collections_open = !config.collections_open,
            Command::Project => config.project_closed = !config.project_closed,
            Command::All => config.all_closed = !config.all_closed,
            Command::Content => config.content_closed = !config.content_closed,
            Command::Filter(class) => {
                config.class_filter = class;
                self.refilter();
            }
            Command::Sort(sort) => {
                config.sort = sort;
                self.refilter();
            }
            Command::Descending => {
                config.descending = !config.descending;
                self.refilter();
            }
            Command::Folders => {
                config.hide_folders = !config.hide_folders;
                self.refilter();
            }
            Command::Search(i) => {
                if let Some(query) = config.history.get(i) {
                    browser.search.set_text(query);
                    self.refilter();
                }
            }
            Command::SaveCollection => {
                config.save_collection(&browser.paths, browser.search.text())
            }
            Command::Collection(i) => {
                if let Some((prefix, query, class)) = config.collections.get(i)
                    && let Some(id) = browser.paths.find(prefix)
                {
                    browser.paths.apply(PathAction::Visit(id));
                    browser.search.set_text(query);
                    config.class_filter = *class;
                    self.refilter();
                }
            }
            Command::Fab => {
                if let Err(e) = std::process::Command::new("explorer.exe")
                    .arg("https://www.fab.com/")
                    .spawn()
                {
                    self.error = Some(format!("Open Fab: {e}"));
                }
            }
            Command::Dismiss => {}
        }
    }

    /// Keep filesystem writes within the resolved project content mount, including junctions.
    fn content_destination(&self) -> Result<(PathBuf, PathBuf), String> {
        let project = self
            .project_file
            .as_deref()
            .and_then(Path::parent)
            .ok_or("No project content mount")?;
        let root = project
            .join("Content")
            .canonicalize()
            .map_err(|e| format!("Resolve project Content: {e}"))?;
        let prefix = self.browser.paths.prefix();
        let relative = if prefix.is_empty() {
            ""
        } else {
            prefix
                .strip_prefix("/Game/")
                .ok_or("Read-only content mount")?
        };
        let target = root
            .join(relative)
            .canonicalize()
            .map_err(|e| format!("Resolve {prefix}: {e}"))?;
        if !target.starts_with(&root) {
            return Err("Folder is outside project Content".into());
        }
        Ok((root, target))
    }

    /// Register a real directory with both path views without renumbering existing items.
    fn create_content_folder(&mut self, name: &str) -> Result<(), String> {
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Err("Use letters, numbers or underscores for a folder name".into());
        }
        let (_, directory) = self
            .content_destination()
            .map_err(|e| format!("New folder: {e}"))?;
        let parent = self.browser.paths.current();
        let target = directory.join(name);
        fs::create_dir(&target).map_err(|e| format!("Create {name}: {e}"))?;
        let current = self.browser.paths.prefix();
        if let Some(other) = &mut self.other_browser
            && let Some(id) = other.paths.find(current)
        {
            other.paths.add_folder(id, name);
            other.refresh(&self.registry.assets);
        }
        let index = self.browser.paths.add_folder(parent, name);
        self.browser.search.clear();
        self.browser.config.class_filter = None;
        self.browser.paths.apply(PathAction::Visit(index));
        self.refilter();
        Ok(())
    }

    /// Import a validated self-contained package at its native mount path without replacing files.
    fn import_package(&mut self, path: &Path) -> Result<(), String> {
        let (root, directory) = self
            .content_destination()
            .map_err(|e| format!("Import: {e}"))?;
        if !path.is_absolute()
            || !path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("uasset") || ext.eq_ignore_ascii_case("umap")
                })
        {
            return Err("Enter an absolute .uasset or .umap path".into());
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Missing Unicode package name")?;
        if name.contains(':') {
            return Err("Invalid package name".into());
        }
        let destination = directory.join(name);
        for ext in ["uexp", "ubulk", "uptnl", "m.ubulk"] {
            if path
                .with_extension(ext)
                .try_exists()
                .map_err(|e| format!("Inspect {ext}: {e}"))?
            {
                return Err(format!("Split package requires its .{ext} sidecar"));
            }
        }
        for ext in ["uasset", "umap", "uexp", "ubulk", "uptnl", "m.ubulk"] {
            if destination
                .with_extension(ext)
                .try_exists()
                .map_err(|e| format!("Inspect destination {ext}: {e}"))?
            {
                return Err(format!(
                    "Destination already contains a .{ext} file for this package"
                ));
            }
        }
        let package = asset_registry::FAssetRegistry::game_package(&root, &destination)
            .map_err(|e| format!("Resolve import package: {e}"))?;
        let key = package.to_ascii_lowercase();
        if self.package_indices.contains_key(&key) {
            return Err(format!("{package} already exists"));
        }
        let mut asset =
            asset_registry::FAssetData::read(path).map_err(|e| format!("Read package: {e}"))?;
        if !asset.package_name.is_empty()
            && asset.package_name != "None"
            && !asset.package_name.eq_ignore_ascii_case(&package)
        {
            return Err(format!("Expected destination {}", asset.package_name));
        }
        let mut source = fs::File::open(path).map_err(|e| format!("Open import source: {e}"))?;
        let mut output =
            fs::File::create_new(&destination).map_err(|e| format!("Create {package}: {e}"))?;
        if let Err(e) = std::io::copy(&mut source, &mut output).and_then(|_| output.sync_all()) {
            drop(output);
            fs::remove_file(&destination).map_err(|cleanup| {
                format!("Copy {package}: {e}. Remove partial file: {cleanup}")
            })?;
            return Err(format!("Copy {package}: {e}"));
        }
        asset.package_name = package;
        asset.path = destination;
        let index = self.registry.assets.len();
        self.registry.assets.push(asset);
        self.package_indices.insert(key, index);
        self.browser.search.clear();
        self.browser.config.class_filter = None;
        for state in std::iter::once(&mut self.browser).chain(self.other_browser.iter_mut()) {
            state.config.index(&self.registry.assets);
            state.refresh(&self.registry.assets);
        }
        self.browser.synced_asset = Some(index);
        Ok(())
    }
}

impl super::FContentBrowserState {
    /// Rebuild only on source, class, sorting or search changes.
    pub(super) fn refresh(&mut self, assets: &[asset_registry::FAssetData]) {
        self.synced_asset = None;
        self.offset = 0;
        self.folder = None;
        self.filtered = content_browser::FAssetView::filter(
            assets,
            self.search.text(),
            &self.paths,
            self.config.hide_folders || self.config.class_filter.is_some(),
        );
        self.config.arrange(&mut self.filtered, assets, &self.paths);
    }
}
