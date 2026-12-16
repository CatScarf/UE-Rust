//! Transform hierarchy traversal, level generation, and tree queries matching UE 6 `FCollectionHierarchyFacade`.

use std::collections::{BTreeSet, VecDeque};
use ue_core::transform::{FQuat, FTransform, FVector};

/// Invalid parent sentinel matching UE 6 `INDEX_NONE`.
pub const INDEX_NONE: i32 = -1;

/// Transform hierarchy storage matching UE 6 `FTransformCollection` transform group attributes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FTransformCollectionData {
    pub transforms: Vec<FTransform>,
    pub parents: Vec<i32>,
    pub children: Vec<BTreeSet<usize>>,
    pub levels: Vec<i32>,
    pub bone_names: Vec<String>,
    pub level_attribute_persistent: bool,
}

impl FTransformCollectionData {
    /// Append a bone transform under `parent` (`INDEX_NONE` for a root) and return its index.
    pub fn add_bone(
        &mut self,
        name: impl Into<String>,
        local_transform: FTransform,
        parent: i32,
    ) -> Result<usize, String> {
        let idx = self.transforms.len();
        if parent >= 0 {
            let p_idx = parent as usize;
            if p_idx >= idx {
                return Err(format!("Invalid parent bone index {parent} for bone {idx}"));
            }
            self.children[p_idx].insert(idx);
        }
        self.transforms.push(local_transform);
        self.parents.push(parent);
        self.children.push(BTreeSet::new());
        self.levels.push(INDEX_NONE);
        self.bone_names.push(name.into());
        Ok(idx)
    }

    /// Return the total number of transforms in the collection.
    pub fn num_transforms(&self) -> usize {
        self.transforms.len()
    }

    /// Construct a default identity transform helper for callers.
    pub fn identity_transform() -> FTransform {
        FTransform {
            rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
            translation: [0.0; 3],
            scale: [1.0, 1.0, 1.0],
        }
    }

    /// Construct a pure-translation `FTransform`.
    pub fn translation_transform(translation: FVector) -> FTransform {
        FTransform {
            rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
            translation,
            scale: [1.0, 1.0, 1.0],
        }
    }
}

/// Hierarchy query and level-generation facade matching UE 6 `Chaos::Facades::FCollectionHierarchyFacade`.
pub struct FCollectionHierarchyFacade<'a> {
    collection: &'a mut FTransformCollectionData,
}

impl<'a> FCollectionHierarchyFacade<'a> {
    /// Bind a mutable hierarchy facade to a transform collection.
    pub fn new(collection: &'a mut FTransformCollectionData) -> Self {
        Self { collection }
    }

    /// Report whether parent and child arrays are structurally synchronized.
    pub fn is_valid(&self) -> bool {
        self.collection.parents.len() == self.collection.children.len()
            && self.collection.parents.len() == self.collection.transforms.len()
    }

    /// Report whether level values have been generated for all transforms.
    pub fn has_level_attribute(&self) -> bool {
        self.collection.levels.len() == self.collection.parents.len()
            && self.collection.levels.iter().all(|&l| l >= 0)
    }

    /// Report whether the level attribute is flagged persistent.
    pub fn is_level_attribute_persistent(&self) -> bool {
        self.collection.level_attribute_persistent && self.has_level_attribute()
    }

    /// Return the first root transform index (`parent == INDEX_NONE`), or `INDEX_NONE` if none exists.
    pub fn get_root_index(&self) -> i32 {
        for (idx, &p) in self.collection.parents.iter().enumerate() {
            if p == INDEX_NONE {
                return idx as i32;
            }
        }
        INDEX_NONE
    }

    /// Return all root transform indices (`parent == INDEX_NONE`) in index order.
    pub fn get_root_indices(&self) -> Vec<usize> {
        self.collection
            .parents
            .iter()
            .enumerate()
            .filter_map(|(idx, &p)| (p == INDEX_NONE).then_some(idx))
            .collect()
    }

    /// Return the direct parent index of `transform_index`, or `INDEX_NONE` for roots.
    pub fn get_parent(&self, transform_index: usize) -> i32 {
        self.collection
            .parents
            .get(transform_index)
            .copied()
            .unwrap_or(INDEX_NONE)
    }

    /// Return sorted child indices for `transform_index`.
    pub fn get_children_as_array(&self, transform_index: usize) -> Vec<usize> {
        self.collection
            .children
            .get(transform_index)
            .map(|set| set.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Report whether `transform_index` has no children.
    pub fn is_leaf(&self, transform_index: usize) -> bool {
        self.collection
            .children
            .get(transform_index)
            .map(BTreeSet::is_empty)
            .unwrap_or(true)
    }

    /// Return all leaf transform indices in ascending order.
    pub fn get_leaves(&self) -> Vec<usize> {
        self.collection
            .children
            .iter()
            .enumerate()
            .filter_map(|(idx, ch)| ch.is_empty().then_some(idx))
            .collect()
    }

    /// Recursively enumerate child transforms matching UE 6 `EnumerateChildTransforms`.
    pub fn enumerate_child_transforms<P, F>(
        &self,
        transform_index: usize,
        should_process: &P,
        process_fn: &mut F,
    ) where
        P: Fn(usize) -> bool,
        F: FnMut(usize),
    {
        if transform_index >= self.collection.children.len() {
            return;
        }
        if should_process(transform_index) {
            process_fn(transform_index);
        } else {
            for &child in &self.collection.children[transform_index] {
                self.enumerate_child_transforms(child, should_process, process_fn);
            }
        }
    }

    /// Return the cached hierarchy depth level of `transform_index`, or `INDEX_NONE` if uncomputed.
    pub fn get_initial_level(&self, transform_index: usize) -> i32 {
        self.collection
            .levels
            .get(transform_index)
            .copied()
            .unwrap_or(INDEX_NONE)
    }

    /// Compute and persist exact hierarchy depth levels in O(N) time matching UE 6 `GenerateLevelAttribute`.
    pub fn generate_level_attribute(&mut self) -> Result<(), String> {
        let n = self.collection.parents.len();
        self.collection.levels.resize(n, INDEX_NONE);
        self.collection.levels.fill(INDEX_NONE);
        self.collection.level_attribute_persistent = true;

        for transform_idx in 0..n {
            if self.collection.levels[transform_idx] != INDEX_NONE {
                continue;
            }
            let mut level = 0i32;
            let mut parent_idx = self.collection.parents[transform_idx];
            let mut steps = 0usize;
            while parent_idx != INDEX_NONE {
                steps += 1;
                if steps > n {
                    return Err(format!(
                        "Cycle detected in hierarchy at bone {transform_idx}"
                    ));
                }
                level += 1;
                let p_usize = parent_idx as usize;
                let parent_level = self.collection.levels[p_usize];
                if parent_level != INDEX_NONE {
                    level += parent_level;
                    break;
                }
                parent_idx = self.collection.parents[p_usize];
            }
            self.collection.levels[transform_idx] = level;

            // Propagate computed depth back up any uninitialized ancestors.
            if level > 0 {
                let mut cur_level = level - 1;
                let mut ancestor = self.collection.parents[transform_idx];
                while ancestor != INDEX_NONE {
                    let a_usize = ancestor as usize;
                    if self.collection.levels[a_usize] != INDEX_NONE {
                        break;
                    }
                    self.collection.levels[a_usize] = cur_level;
                    cur_level -= 1;
                    ancestor = self.collection.parents[a_usize];
                }
            }
        }
        Ok(())
    }

    /// Return the maximum hierarchy depth across all transforms (`-1` if empty or uncomputed).
    pub fn get_max_level(&self) -> i32 {
        self.collection
            .levels
            .iter()
            .copied()
            .max()
            .unwrap_or(INDEX_NONE)
    }

    /// Return all transform indices located at exact depth `level`.
    pub fn get_transforms_in_level(&self, level: i32) -> Vec<usize> {
        self.collection
            .levels
            .iter()
            .enumerate()
            .filter_map(|(idx, &l)| (l == level).then_some(idx))
            .collect()
    }

    /// Return transform indices ordered breadth-first from roots to deepest leaves.
    pub fn compute_transform_indices_in_breadth_first_order(&self) -> Vec<usize> {
        let mut order = Vec::with_capacity(self.collection.parents.len());
        let mut queue: VecDeque<usize> = self.get_root_indices().into();
        while let Some(node) = queue.pop_front() {
            order.push(node);
            if let Some(children) = self.collection.children.get(node) {
                for &child in children {
                    queue.push_back(child);
                }
            }
        }
        order
    }

    /// Return transform indices ordered depth-first (pre-order) from roots.
    pub fn compute_transform_indices_in_depth_first_order(&self) -> Vec<usize> {
        let mut order = Vec::with_capacity(self.collection.parents.len());
        let mut stack = self.get_root_indices();
        stack.reverse();
        while let Some(node) = stack.pop() {
            order.push(node);
            if let Some(children) = self.collection.children.get(node) {
                for &child in children.iter().rev() {
                    stack.push(child);
                }
            }
        }
        order
    }
}
