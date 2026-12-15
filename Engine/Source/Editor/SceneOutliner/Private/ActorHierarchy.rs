use std::collections::{BTreeMap, BTreeSet};
use ue_engine::UWorld;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Folder([u32; 4]),
    Actor(usize),
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum EOutlinerColumn {
    #[default]
    Label,
    Type,
}

#[derive(Default)]
pub struct FActorHierarchy {
    column: EOutlinerColumn,
    descending: bool,
    manual: bool,
    actor_count: usize,
    children: BTreeMap<Option<Item>, Vec<Item>>,
    parents: BTreeMap<Item, Item>,
    collapsed: BTreeSet<Item>,
}

#[derive(Clone, Copy)]
pub struct Row {
    pub item: Item,
    pub depth: i32,
    pub open: bool,
    pub branch: bool,
}

impl FActorHierarchy {
    /// Build the saved folder tree and give actor attachments precedence over folder placement.
    pub fn load(world: &UWorld) -> Self {
        let mut tree = Self::default();
        let Some(partition) = &world.partition else {
            return tree;
        };
        let folder = |mut key| {
            while let Some(value) = partition.folders.get(&key) {
                if !value.deleted {
                    return Some(Item::Folder(key));
                }
                key = value.parent;
            }
            None
        };
        for value in partition.folders.values().filter(|v| !v.deleted) {
            let item = Item::Folder(value.guid);
            tree.add(folder(value.parent), item);
            if !value.expanded {
                tree.collapsed.insert(item);
            }
        }
        let listed = |actor: &ue_engine::partition::FWorldPartitionActorDesc| {
            partition
                .persistent_level
                .as_ref()
                .is_none_or(|level| !level.unlisted_actors.contains(&actor.guid))
        };
        let indices: BTreeMap<_, _> = partition
            .actors
            .iter()
            .enumerate()
            .filter(|(_, a)| listed(a))
            .map(|(i, a)| (a.guid, i))
            .collect();
        for (i, a) in partition.actors.iter().enumerate() {
            if !listed(a) {
                continue;
            }
            tree.actor_count += 1;
            let parent = indices
                .get(&a.parent)
                .copied()
                .map(Item::Actor)
                .or_else(|| folder(a.folder));
            tree.add(parent, Item::Actor(i));
        }
        tree.sort_children(world);
        tree
    }

    /// Apply the current column to siblings while keeping descendant subtrees intact.
    pub fn sort_children(&mut self, world: &UWorld) {
        let Some(p) = &world.partition else {
            return;
        };
        let label = |item: Item| match item {
            Item::Actor(i) => (1, world.actors[i].label.as_str()),
            Item::Folder(id) => (0, p.folders[&id].label.as_str()),
        };
        let kind = |item: Item| match item {
            Item::Actor(i) => p.actors[i].class.as_str(),
            Item::Folder(_) => slate_core::FText::localized(
                "SceneOutlinerActorInfoColumn",
                "FolderTypeName",
                "Folder",
            ),
        };
        for items in self.children.values_mut() {
            items.sort_by(|&a, &b| {
                let order = match self.column {
                    EOutlinerColumn::Label => {
                        let (first, x) = label(a);
                        let (second, y) = label(b);
                        first
                            .cmp(&second)
                            .then_with(|| ue_core::comparison_utility::compare_natural_order(x, y))
                    }
                    EOutlinerColumn::Type => kind(a).cmp(kind(b)),
                };
                if self.descending {
                    order.reverse()
                } else {
                    order
                }
            });
        }
    }

    /// Reverse an active column or begin a newly selected column in ascending order.
    pub fn sort(&mut self, world: &UWorld, column: EOutlinerColumn) {
        self.descending = self.column == column && !self.descending;
        self.column = column;
        self.manual = true;
        self.sort_children(world);
    }

    /// Expose the primary sort arrow only after a manual header click.
    pub fn sort_indicator(&self, column: EOutlinerColumn) -> Option<bool> {
        (self.manual && self.column == column).then_some(self.descending)
    }

    /// Keep a reverse edge for revealing selected actors and matching ancestors.
    fn add(&mut self, parent: Option<Item>, child: Item) {
        self.children.entry(parent).or_default().push(child);
        if let Some(p) = parent {
            self.parents.insert(child, p);
        }
    }

    /// Count displayable actors before applying text filters or collapsing branches.
    pub fn actor_count(&self, world: &UWorld) -> usize {
        if world.partition.is_some() {
            self.actor_count
        } else {
            world.actors.len()
        }
    }

    /// Refresh parent edges while keeping the active sort and expansion preferences.
    pub fn rebuild(&mut self, world: &UWorld) {
        let tree = Self::load(world);
        self.actor_count = tree.actor_count;
        self.children = tree.children;
        self.parents = tree.parents;
        self.sort_children(world);
    }

    /// Flip the expansion state while retaining descendant preferences.
    pub fn toggle(&mut self, item: Item) {
        if !self.collapsed.remove(&item) {
            self.collapsed.insert(item);
        }
    }

    /// Expand all parents required to see an actor selected in the viewport.
    pub fn reveal(&mut self, index: usize) {
        self.reveal_item(Item::Actor(index));
    }

    /// Open every ancestor of a newly selected tree item.
    pub fn reveal_item(&mut self, mut cursor: Item) {
        while let Some(&parent) = self.parents.get(&cursor) {
            self.collapsed.remove(&parent);
            cursor = parent;
        }
    }

    /// Apply a branch toggle to either its full subtree or the other selected rows.
    pub fn expand_click(&mut self, item: Item, recursive: bool, selected: &[Item]) {
        let expand = self.collapsed.contains(&item);
        let mut stack = vec![item];
        if !recursive && selected.contains(&item) {
            stack.extend(selected.iter().copied().filter(|&other| other != item));
        }
        while let Some(node) = stack.pop() {
            if let Some(children) = self.children.get(&Some(node)) {
                if expand {
                    self.collapsed.remove(&node);
                } else {
                    self.collapsed.insert(node);
                }
                if recursive {
                    stack.extend(children.iter().copied());
                }
            }
        }
    }

    /// List attached and nested actors independently of expansion state.
    pub fn descendants(&self, item: Item) -> Vec<usize> {
        let mut stack = vec![item];
        let mut rows = Vec::new();
        while let Some(node) = stack.pop() {
            if let Item::Actor(i) = node {
                rows.push(i);
            }
            if let Some(members) = self.children.get(&Some(node)) {
                stack.extend(members);
            }
        }
        rows
    }

    /// Apply expansion to every parent, including branches hidden under closed ancestors.
    pub fn set_expanded(&mut self, expanded: bool) {
        self.collapsed.clear();
        if !expanded {
            self.collapsed
                .extend(self.children.keys().flatten().copied());
        }
    }

    /// Keep matching items and the ancestors needed to navigate to them.
    fn filtered(
        &self,
        world: &UWorld,
        terms: &[&str],
        drawable: bool,
        selected: Option<&dyn Fn(usize) -> bool>,
    ) -> BTreeSet<Item> {
        let mut keep = BTreeSet::new();
        for &item in self.children.values().flatten() {
            let text = match item {
                Item::Actor(i) => {
                    if (drawable && !world.has_bounds(i))
                        || selected.is_some_and(|accept| !accept(i))
                    {
                        continue;
                    }
                    if terms.is_empty() {
                        String::new()
                    } else {
                        let kind = world
                            .partition
                            .as_ref()
                            .map_or("Box", |p| p.actors[i].class.as_str());
                        format!(
                            "{} {kind} {}",
                            world.actors[i].label,
                            slate_core::FText::class_name(kind)
                        )
                        .to_lowercase()
                    }
                }
                Item::Folder(guid) => {
                    if drawable || selected.is_some() {
                        continue;
                    }
                    let Some(partition) = &world.partition else {
                        continue;
                    };
                    partition.folders[&guid].label.to_lowercase()
                }
            };
            if !terms.iter().all(|s| text.contains(s)) {
                continue;
            }
            let mut cursor = item;
            while keep.insert(cursor) {
                let Some(&parent) = self.parents.get(&cursor) else {
                    break;
                };
                cursor = parent;
            }
        }
        keep
    }

    /// Flatten visible branches iteratively, retaining original world indices after sorting.
    pub fn rows(&self, world: &UWorld, query: &str, drawable: bool) -> Vec<Row> {
        self.rows_for(world, query, drawable, None)
    }

    /// Intersect the active actor predicate with the text and geometry filters.
    pub fn rows_for(
        &self,
        world: &UWorld,
        query: &str,
        drawable: bool,
        selected: Option<&dyn Fn(usize) -> bool>,
    ) -> Vec<Row> {
        let text = query.to_lowercase();
        let terms: Vec<_> = text.split_whitespace().collect();
        if world.partition.is_none() {
            let mut rows: Vec<_> = world
                .actors
                .iter()
                .enumerate()
                .filter_map(|(i, actor)| {
                    if (drawable && !world.has_bounds(i))
                        || selected.is_some_and(|accept| !accept(i))
                    {
                        return None;
                    }
                    let label = format!("{} Box", actor.label).to_lowercase();
                    terms.iter().all(|s| label.contains(s)).then_some(Row {
                        item: Item::Actor(i),
                        depth: 0,
                        open: false,
                        branch: false,
                    })
                })
                .collect();
            if self.manual && self.column == EOutlinerColumn::Label {
                rows.sort_by(|left, right| {
                    let (Item::Actor(a), Item::Actor(b)) = (left.item, right.item) else {
                        return left.item.cmp(&right.item);
                    };
                    let order = ue_core::comparison_utility::compare_natural_order(
                        &world.actors[a].label,
                        &world.actors[b].label,
                    );
                    if self.descending {
                        order.reverse()
                    } else {
                        order
                    }
                });
            }
            return rows;
        }
        let filter = (!terms.is_empty() || drawable || selected.is_some())
            .then(|| self.filtered(world, &terms, drawable, selected));
        let allowed = |item: &Item| filter.as_ref().is_none_or(|set| set.contains(item));
        let mut rows = Vec::new();
        let mut stack: Vec<_> = self
            .children
            .get(&None)
            .into_iter()
            .flatten()
            .rev()
            .map(|&item| (item, 0))
            .collect();
        while let Some((item, depth)) = stack.pop() {
            if !allowed(&item) {
                continue;
            }
            let children = self
                .children
                .get(&Some(item))
                .map_or(&[][..], Vec::as_slice);
            let branch = children.iter().any(allowed);
            let open = branch && (!terms.is_empty() || !self.collapsed.contains(&item));
            rows.push(Row {
                item,
                depth,
                open,
                branch,
            });
            if open {
                stack.extend(children.iter().rev().map(|&child| (child, depth + 1)));
            }
        }
        rows
    }
}
