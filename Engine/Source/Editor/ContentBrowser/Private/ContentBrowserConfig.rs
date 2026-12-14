use crate::{FAssetViewItem, SPathView};
use asset_registry::FAssetData;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BrowserMenu {
    Add,
    Settings,
    Filter,
    Sort,
    History,
    Paths(usize),
    Collections,
    Import,
    Folder,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BrowserAction {
    Menu(BrowserMenu),
    Lock,
    Sources,
    Favorite,
    Favorites,
    Collections,
    Project,
    All,
    Content,
    Filter(Option<usize>),
    Sort(AssetSort),
    Descending,
    Folders,
    Search(usize),
    Collection(usize),
    SaveCollection,
    Fab,
    Accept,
    Edit,
    Clear,
    Dismiss,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum AssetSort {
    #[default]
    Registry,
    Name,
    Type,
    Path,
}

#[derive(Default, Clone)]
pub struct FContentBrowserConfig {
    pub popup: Option<BrowserMenu>,
    pub menu_scroll: usize,
    pub locked: bool,
    pub favorites_open: bool,
    pub collections_open: bool,
    pub project_closed: bool,
    pub all_closed: bool,
    pub content_closed: bool,
    pub hide_folders: bool,
    pub favorites: BTreeSet<String>,
    pub classes: Vec<String>,
    pub class_filter: Option<usize>,
    pub sort: AssetSort,
    pub descending: bool,
    pub history: Vec<String>,
    pub collections: Vec<(String, String, Option<usize>)>,
    pub input: slate::SSearchBox,
    pub message: Option<String>,
}

impl FContentBrowserConfig {
    /// Index class choices once per registry change and retain the active class by name.
    pub fn index(&mut self, assets: &[FAssetData]) {
        let previous = self.class_filter.and_then(|i| self.classes.get(i)).cloned();
        let classes: BTreeSet<_> = assets
            .iter()
            .filter(|a| SPathView::visible_package(&a.package_name))
            .map(|a| a.class.as_str())
            .collect();
        let indexed: Vec<_> = classes.into_iter().map(str::to_owned).collect();
        for (_, _, filter) in &mut self.collections {
            *filter = filter
                .and_then(|i| self.classes.get(i))
                .and_then(|name| indexed.binary_search(name).ok());
        }
        self.classes = indexed;
        self.class_filter = previous.and_then(|name| self.classes.iter().position(|v| *v == name));
    }

    /// Preserve the most recent unique search expressions in display order.
    pub fn remember(&mut self, query: &str) {
        let query = query.trim();
        if !query.is_empty() {
            self.history.retain(|v| v != query);
            self.history.insert(0, query.to_owned());
            self.history.truncate(10);
        }
    }

    /// Save a scoped dynamic collection in the current browser session.
    pub fn save_collection(&mut self, paths: &SPathView, query: &str) {
        let entry = (
            paths.prefix().to_owned(),
            query.to_owned(),
            self.class_filter,
        );
        if !self.collections.contains(&entry) {
            self.collections.push(entry);
        }
        self.collections_open = true;
    }

    /// Combine backend type filtering with stable registry ordering and folder-first sorting.
    pub fn arrange(
        &self,
        items: &mut Vec<FAssetViewItem>,
        assets: &[FAssetData],
        paths: &SPathView,
    ) {
        use FAssetViewItem::{Asset, Folder};
        if let Some(filter) = self.class_filter.and_then(|i| self.classes.get(i)) {
            items.retain(|item| matches!(item,Asset(i) if &assets[*i].class==filter));
        }
        if self.sort == AssetSort::Registry && !self.descending {
            return;
        }
        items.sort_by(|a, b| {
            let order = match (*a, *b) {
                (Folder(i), Folder(j)) => paths.name(i).cmp(paths.name(j)),
                (Asset(i), Asset(j)) => {
                    let (a, b) = (&assets[i], &assets[j]);
                    match self.sort {
                        AssetSort::Registry => i.cmp(&j),
                        AssetSort::Name => a.name.cmp(&b.name),
                        AssetSort::Type => a.class.cmp(&b.class).then_with(|| a.name.cmp(&b.name)),
                        AssetSort::Path => a.package_name.cmp(&b.package_name),
                    }
                }
                (Folder(_), _) => return std::cmp::Ordering::Less,
                (_, Folder(_)) => return std::cmp::Ordering::Greater,
            };
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
    }
}
