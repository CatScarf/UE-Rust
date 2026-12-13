use std::collections::{BTreeMap, BTreeSet};
use ue_engine::UWorld;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Folder([u32; 4]),
    Actor(usize),
}

#[derive(Default)]
pub struct FActorHierarchy {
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
        let indices: BTreeMap<_, _> = partition
            .actors
            .iter()
            .enumerate()
            .map(|(i, a)| (a.guid, i))
            .collect();
        for (i, a) in partition.actors.iter().enumerate() {
            let parent = indices
                .get(&a.parent)
                .copied()
                .map(Item::Actor)
                .or_else(|| folder(a.folder));
            tree.add(parent, Item::Actor(i));
        }
        for items in tree.children.values_mut() {
            items.sort_by_cached_key(|&item| match item {
                Item::Actor(i) => (1, world.actors[i].label.to_lowercase()),
                Item::Folder(id) => (0, partition.folders[&id].label.to_lowercase()),
            });
        }
        tree
    }

    /// Keep a reverse edge for revealing selected actors and matching ancestors.
    fn add(&mut self, parent: Option<Item>, child: Item) {
        self.children.entry(parent).or_default().push(child);
        if let Some(p) = parent {
            self.parents.insert(child, p);
        }
    }

    /// Flip the expansion state while retaining descendant preferences.
    pub fn toggle(&mut self, item: Item) {
        if !self.collapsed.remove(&item) {
            self.collapsed.insert(item);
        }
    }

    /// Expand all parents required to see an actor selected in the viewport.
    pub fn reveal(&mut self, index: usize) {
        let mut cursor = Item::Actor(index);
        while let Some(&parent) = self.parents.get(&cursor) {
            self.collapsed.remove(&parent);
            cursor = parent;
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

    /// Apply one consistent visibility change to every drawable descendant.
    pub fn toggle_visibility(&self, item: Item, world: &mut UWorld) {
        let members: Vec<_> = self
            .descendants(item)
            .into_iter()
            .filter(|&i| world.visibility(i).is_some())
            .collect();
        let show = !members.iter().any(|&i| world.visibility(i) == Some(true));
        for i in members {
            world.set_visibility(i, show);
        }
    }

    /// Keep matching items and the ancestors needed to navigate to them.
    fn filtered(&self, world: &UWorld, terms: &[&str], drawable: bool) -> BTreeSet<Item> {
        let mut keep = BTreeSet::new();
        for &item in self.children.values().flatten() {
            let text = match item {
                Item::Actor(i) => {
                    if drawable && !world.has_bounds(i) {
                        continue;
                    }
                    if terms.is_empty() {
                        String::new()
                    } else {
                        let kind = world
                            .partition
                            .as_ref()
                            .map_or("Box", |p| p.actors[i].class.as_str());
                        format!("{} {kind}", world.actors[i].label).to_lowercase()
                    }
                }
                Item::Folder(guid) => {
                    if drawable {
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
        let text = query.to_lowercase();
        let terms: Vec<_> = text.split_whitespace().collect();
        if world.partition.is_none() {
            return world
                .actors
                .iter()
                .enumerate()
                .filter_map(|(i, actor)| {
                    if drawable && !world.has_bounds(i) {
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
        }
        let filter =
            (!terms.is_empty() || drawable).then(|| self.filtered(world, &terms, drawable));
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
