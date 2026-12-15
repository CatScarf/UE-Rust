use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use ue_core::transform::FVector;

use super::bounding_volume::FAABB3;

/// Marker stored in child and parent fields of unused nodes.
const NULL_NODE: usize = usize::MAX;

/// Fattening parameters used when a dynamic tree leaf is inserted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FAABBTreeConfig {
    pub padding: f64,
    pub enlarge_percent: f64,
}

impl Default for FAABBTreeConfig {
    /// Build the exact-bounds configuration used for static and deterministic trees.
    fn default() -> Self {
        Self {
            padding: 0.,
            enlarge_percent: 0.,
        }
    }
}

impl FAABBTreeConfig {
    /// Build the upstream dynamic-tree configuration with padding and enlargement.
    pub fn dynamic() -> Self {
        Self {
            padding: 5.,
            enlarge_percent: 0.1,
        }
    }
}

/// Summary returned after validating a tree's links and bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FAABBTreeStats {
    pub nodes: usize,
    pub leaves: usize,
    pub height: i32,
    pub payloads: usize,
}

/// One leaf or internal node of a binary AABB hierarchy.
#[derive(Clone, Debug)]
struct TAABBTreeNode<TPayload> {
    bounds: FAABB3,
    parent: usize,
    child1: usize,
    child2: usize,
    payload: Option<TPayload>,
    height: i32,
}

impl<TPayload> TAABBTreeNode<TPayload> {
    /// Report whether this node stores a payload rather than two children.
    fn is_leaf(&self) -> bool {
        self.payload.is_some()
    }
}

/// Dynamic binary AABB tree with surface-area sibling selection and height balancing.
pub struct TAABBTree<TPayload>
where
    TPayload: Copy + Eq + Hash,
{
    config: FAABBTreeConfig,
    nodes: Vec<TAABBTreeNode<TPayload>>,
    free: Vec<usize>,
    payload_to_node: HashMap<TPayload, usize>,
    root: usize,
}

/// Default tree keyed by payload indices, matching the Chaos spatial acceleration use.
pub type FAABBTree = TAABBTree<usize>;

impl<TPayload> Default for TAABBTree<TPayload>
where
    TPayload: Copy + Eq + Hash,
{
    /// Construct an empty tree with exact leaf bounds.
    fn default() -> Self {
        Self::new()
    }
}

impl<TPayload> TAABBTree<TPayload>
where
    TPayload: Copy + Eq + Hash,
{
    /// Construct an empty tree with exact leaf bounds.
    pub fn new() -> Self {
        Self {
            config: FAABBTreeConfig::default(),
            nodes: Vec::new(),
            free: Vec::new(),
            payload_to_node: HashMap::new(),
            root: NULL_NODE,
        }
    }

    /// Construct an empty tree with validated leaf fattening parameters.
    pub fn with_config(config: FAABBTreeConfig) -> Result<Self, String> {
        if !config.padding.is_finite()
            || config.padding < 0.
            || !config.enlarge_percent.is_finite()
            || config.enlarge_percent < 0.
        {
            return Err(format!(
                "Invalid AABB tree padding {} or enlargement {}",
                config.padding, config.enlarge_percent
            ));
        }
        let mut tree = Self::new();
        tree.config = config;
        Ok(tree)
    }

    /// Build a tree from payload bounds in iteration order.
    pub fn build(items: impl IntoIterator<Item = (TPayload, FAABB3)>) -> Result<Self, String> {
        let mut tree = Self::new();
        for (payload, bounds) in items {
            tree.insert(payload, bounds)
                .map_err(|error| format!("Failed to build AABB tree: {error}"))?;
        }
        Ok(tree)
    }

    /// Remove every payload and recycle all node slots.
    pub fn clear(&mut self) {
        self.nodes.clear();
        self.free.clear();
        self.payload_to_node.clear();
        self.root = NULL_NODE;
    }

    /// Count the stored payloads.
    pub fn len(&self) -> usize {
        self.payload_to_node.len()
    }

    /// Report whether the tree holds no payloads.
    pub fn is_empty(&self) -> bool {
        self.payload_to_node.is_empty()
    }

    /// Report whether a payload is stored in the tree.
    pub fn contains(&self, payload: &TPayload) -> bool {
        self.payload_to_node.contains_key(payload)
    }

    /// Compute the fattened leaf bounds for new geometry.
    fn fatten(&self, bounds: FAABB3) -> FAABB3 {
        let mut fat = bounds;
        if self.config.padding > 0. {
            fat.thicken(self.config.padding);
        }
        if self.config.enlarge_percent > 0. {
            let extents = bounds.extents();
            fat.thicken_symmetrically(
                extents.map(|extent| extent * self.config.enlarge_percent * 0.5),
            );
        }
        fat
    }

    /// Insert a payload with its source bounds and fattened leaf storage.
    pub fn insert(&mut self, payload: TPayload, bounds: FAABB3) -> Result<(), String> {
        if self.payload_to_node.contains_key(&payload) {
            return Err("AABB tree already contains the payload".into());
        }
        if !bounds.is_valid() {
            return Err(format!("Invalid AABB tree bounds {bounds:?}"));
        }
        let leaf = self.allocate_node(TAABBTreeNode {
            bounds: self.fatten(bounds),
            parent: NULL_NODE,
            child1: NULL_NODE,
            child2: NULL_NODE,
            payload: Some(payload),
            height: 0,
        });
        self.payload_to_node.insert(payload, leaf);
        self.insert_leaf(leaf);
        Ok(())
    }

    /// Remove a payload and return whether it was present.
    pub fn remove(&mut self, payload: &TPayload) -> bool {
        let Some(leaf) = self.payload_to_node.remove(payload) else {
            return false;
        };
        self.remove_leaf(leaf);
        true
    }

    /// Move a leaf when new bounds escape its stored fattened bounds.
    pub fn update(&mut self, payload: TPayload, bounds: FAABB3) -> Result<bool, String> {
        if !bounds.is_valid() {
            return Err(format!("Invalid updated AABB tree bounds {bounds:?}"));
        }
        let Some(&leaf) = self.payload_to_node.get(&payload) else {
            return Ok(false);
        };
        let Some(node) = self.nodes.get(leaf) else {
            return Err("AABB tree payload points at a missing node".into());
        };
        if node.bounds.contains(&bounds) {
            return Ok(true);
        }
        self.remove(&payload);
        self.insert(payload, bounds)
            .map_err(|error| format!("Failed to reinsert updated AABB tree payload: {error}"))?;
        Ok(true)
    }

    /// Look up the stored bounds for one payload.
    pub fn get_bounds(&self, payload: &TPayload) -> Option<FAABB3> {
        let leaf = *self.payload_to_node.get(payload)?;
        self.nodes.get(leaf).map(|node| node.bounds)
    }

    /// Return the bounds stored at the root node.
    pub fn root_bounds(&self) -> Option<FAABB3> {
        self.nodes.get(self.root).map(|node| node.bounds)
    }

    /// Allocate a node from the free list or append a new slot.
    fn allocate_node(&mut self, node: TAABBTreeNode<TPayload>) -> usize {
        match self.free.pop() {
            Some(index) => {
                self.nodes[index] = node;
                index
            }
            None => {
                self.nodes.push(node);
                self.nodes.len() - 1
            }
        }
    }

    /// Return a node slot to the free list and clear its outgoing links.
    fn release_node(&mut self, index: usize) {
        if let Some(node) = self.nodes.get_mut(index) {
            node.bounds = FAABB3::empty();
            node.parent = NULL_NODE;
            node.child1 = NULL_NODE;
            node.child2 = NULL_NODE;
            node.payload = None;
            node.height = 0;
        }
        self.free.push(index);
    }

    /// Read node bounds while treating the null sentinel as empty.
    fn node_bounds(&self, index: usize) -> FAABB3 {
        self.nodes
            .get(index)
            .map(|node| node.bounds)
            .unwrap_or_else(FAABB3::empty)
    }

    /// Read node height while treating the null sentinel as empty.
    fn node_height(&self, index: usize) -> i32 {
        self.nodes.get(index).map(|node| node.height).unwrap_or(-1)
    }

    /// Estimate insertion cost for descending into one candidate child.
    fn child_cost(&self, child: usize, parent_combined_area: f64, leaf_bounds: &FAABB3) -> f64 {
        let node = &self.nodes[child];
        let combined = node.bounds.union(leaf_bounds).area();
        if node.is_leaf() {
            combined
        } else {
            (combined - node.bounds.area()) + 2. * parent_combined_area
        }
    }

    /// Attach a leaf using surface-area sibling selection, then repair ancestors.
    fn insert_leaf(&mut self, leaf: usize) {
        if self.root == NULL_NODE {
            self.root = leaf;
            self.nodes[leaf].parent = NULL_NODE;
            return;
        }
        let leaf_bounds = self.nodes[leaf].bounds;
        let mut index = self.root;
        while !self.nodes[index].is_leaf() {
            let child1 = self.nodes[index].child1;
            let child2 = self.nodes[index].child2;
            let combined_area = self.nodes[index].bounds.union(&leaf_bounds).area();
            let cost1 = self.child_cost(child1, combined_area, &leaf_bounds);
            let cost2 = self.child_cost(child2, combined_area, &leaf_bounds);
            let own_cost = 2. * combined_area;
            if own_cost < cost1 && own_cost < cost2 {
                break;
            }
            index = if cost1 < cost2 { child1 } else { child2 };
        }
        let sibling = index;
        let old_parent = self.nodes[sibling].parent;
        let sibling_bounds = self.nodes[sibling].bounds;
        let sibling_height = self.nodes[sibling].height;
        let new_parent = self.allocate_node(TAABBTreeNode {
            bounds: sibling_bounds.union(&leaf_bounds),
            parent: old_parent,
            child1: sibling,
            child2: leaf,
            payload: None,
            height: sibling_height + 1,
        });
        self.nodes[sibling].parent = new_parent;
        self.nodes[leaf].parent = new_parent;
        if old_parent == NULL_NODE {
            self.root = new_parent;
        } else if self.nodes[old_parent].child1 == sibling {
            self.nodes[old_parent].child1 = new_parent;
        } else {
            self.nodes[old_parent].child2 = new_parent;
        }
        self.repair_from(self.nodes[leaf].parent);
    }

    /// Detach a leaf and promote its sibling while repairing ancestors.
    fn remove_leaf(&mut self, leaf: usize) {
        if leaf == self.root {
            self.root = NULL_NODE;
            self.release_node(leaf);
            return;
        }
        let parent = self.nodes[leaf].parent;
        let grand_parent = self.nodes[parent].parent;
        let sibling = if self.nodes[parent].child1 == leaf {
            self.nodes[parent].child2
        } else {
            self.nodes[parent].child1
        };
        if grand_parent == NULL_NODE {
            self.root = sibling;
            self.nodes[sibling].parent = NULL_NODE;
            self.release_node(parent);
            self.release_node(leaf);
            return;
        }
        if self.nodes[grand_parent].child1 == parent {
            self.nodes[grand_parent].child1 = sibling;
        } else {
            self.nodes[grand_parent].child2 = sibling;
        }
        self.nodes[sibling].parent = grand_parent;
        self.release_node(parent);
        self.release_node(leaf);
        self.repair_from(grand_parent);
    }

    /// Walk toward the root, balancing rotations and recomputing node metadata.
    fn repair_from(&mut self, mut index: usize) {
        while index != NULL_NODE {
            self.balance(index);
            let child1 = self.nodes[index].child1;
            let child2 = self.nodes[index].child2;
            self.nodes[index].bounds = self.node_bounds(child1).union(&self.node_bounds(child2));
            self.nodes[index].height = 1 + self.node_height(child1).max(self.node_height(child2));
            index = self.nodes[index].parent;
        }
    }

    /// Rotate a taller subtree upward to keep the hierarchy logarithmic.
    fn balance(&mut self, index: usize) {
        if index == NULL_NODE || self.nodes[index].is_leaf() {
            return;
        }
        let child_b = self.nodes[index].child1;
        let child_c = self.nodes[index].child2;
        let height_b = self.node_height(child_b);
        let height_c = self.node_height(child_c);
        if height_c > height_b + 1 {
            self.rotate_c_up(index, child_b, child_c, height_b);
        } else if height_b > height_c + 1 {
            self.rotate_b_up(index, child_b, child_c, height_c);
        }
    }

    /// Rotate the second child above a node with a left-heavy subtree.
    fn rotate_c_up(&mut self, index: usize, child_b: usize, child_c: usize, height_b: i32) {
        let child_d = self.nodes[child_c].child1;
        let child_e = self.nodes[child_c].child2;
        let old_parent = self.nodes[index].parent;
        self.nodes[child_c].child1 = index;
        self.nodes[child_c].parent = old_parent;
        self.nodes[index].parent = child_c;
        if old_parent == NULL_NODE {
            self.root = child_c;
        } else if self.nodes[old_parent].child1 == index {
            self.nodes[old_parent].child1 = child_c;
        } else {
            self.nodes[old_parent].child2 = child_c;
        }
        let height_d = self.node_height(child_d);
        let height_e = self.node_height(child_e);
        if height_d > height_e {
            self.nodes[child_c].child2 = child_d;
            self.nodes[index].child2 = child_e;
            self.nodes[child_e].parent = index;
            let a_bounds = self.node_bounds(child_b).union(&self.node_bounds(child_e));
            self.nodes[index].bounds = a_bounds;
            self.nodes[index].height = 1 + height_b.max(height_e);
            self.nodes[child_c].bounds = a_bounds.union(&self.node_bounds(child_d));
            self.nodes[child_c].height = 1 + self.nodes[index].height.max(height_d);
        } else {
            self.nodes[child_c].child2 = child_e;
            self.nodes[index].child2 = child_d;
            self.nodes[child_d].parent = index;
            let a_bounds = self.node_bounds(child_b).union(&self.node_bounds(child_d));
            self.nodes[index].bounds = a_bounds;
            self.nodes[index].height = 1 + height_b.max(height_d);
            self.nodes[child_c].bounds = a_bounds.union(&self.node_bounds(child_e));
            self.nodes[child_c].height = 1 + self.nodes[index].height.max(height_e);
        }
    }

    /// Rotate the first child above a node with a right-heavy subtree.
    fn rotate_b_up(&mut self, index: usize, child_b: usize, child_c: usize, height_c: i32) {
        let child_f = self.nodes[child_b].child1;
        let child_g = self.nodes[child_b].child2;
        let old_parent = self.nodes[index].parent;
        self.nodes[child_b].child1 = index;
        self.nodes[child_b].parent = old_parent;
        self.nodes[index].parent = child_b;
        if old_parent == NULL_NODE {
            self.root = child_b;
        } else if self.nodes[old_parent].child1 == index {
            self.nodes[old_parent].child1 = child_b;
        } else {
            self.nodes[old_parent].child2 = child_b;
        }
        let height_f = self.node_height(child_f);
        let height_g = self.node_height(child_g);
        if height_f > height_g {
            self.nodes[child_b].child2 = child_f;
            self.nodes[index].child1 = child_g;
            self.nodes[child_g].parent = index;
            let a_bounds = self.node_bounds(child_c).union(&self.node_bounds(child_g));
            self.nodes[index].bounds = a_bounds;
            self.nodes[index].height = 1 + height_c.max(height_g);
            self.nodes[child_b].bounds = a_bounds.union(&self.node_bounds(child_f));
            self.nodes[child_b].height = 1 + self.nodes[index].height.max(height_f);
        } else {
            self.nodes[child_b].child2 = child_g;
            self.nodes[index].child1 = child_f;
            self.nodes[child_f].parent = index;
            let a_bounds = self.node_bounds(child_c).union(&self.node_bounds(child_f));
            self.nodes[index].bounds = a_bounds;
            self.nodes[index].height = 1 + height_c.max(height_f);
            self.nodes[child_b].bounds = a_bounds.union(&self.node_bounds(child_g));
            self.nodes[child_b].height = 1 + self.nodes[index].height.max(height_g);
        }
    }

    /// Report every payload whose stored bounds overlap a query AABB.
    pub fn overlap(
        &self,
        query: &FAABB3,
        mut visit: impl FnMut(TPayload, &FAABB3) -> bool,
    ) -> usize {
        if self.root == NULL_NODE || !query.is_valid() {
            return 0;
        }
        let mut reported = 0;
        let mut stack = vec![self.root];
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            if !node.bounds.intersects(query) {
                continue;
            }
            if let Some(payload) = node.payload {
                if !visit(payload, &node.bounds) {
                    break;
                }
                reported += 1;
            } else {
                stack.push(node.child1);
                stack.push(node.child2);
            }
        }
        reported
    }

    /// Report every payload whose stored bounds a finite ray can reach.
    pub fn raycast(
        &self,
        start: FVector,
        direction: FVector,
        length: f64,
        mut visit: impl FnMut(TPayload, &FAABB3, f64) -> bool,
    ) -> usize {
        if self.root == NULL_NODE || !length.is_finite() || length < 0. {
            return 0;
        }
        let magnitude = direction[0].hypot(direction[1]).hypot(direction[2]);
        if !magnitude.is_finite() || magnitude <= f64::EPSILON {
            return 0;
        }
        let dir = direction.map(|value| value / magnitude);
        let mut reported = 0;
        let mut stack = vec![self.root];
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            let Some(hit) = node.bounds.raycast_normalized(start, dir, length) else {
                continue;
            };
            if let Some(payload) = node.payload {
                if !visit(payload, &node.bounds, hit.entry) {
                    break;
                }
                reported += 1;
            } else {
                stack.push(node.child1);
                stack.push(node.child2);
            }
        }
        reported
    }

    /// Report every payload whose bounds expanded by an extent intersect the sweep.
    pub fn sweep(
        &self,
        start: FVector,
        direction: FVector,
        extent: FVector,
        length: f64,
        mut visit: impl FnMut(TPayload, &FAABB3, f64) -> bool,
    ) -> usize {
        if self.root == NULL_NODE
            || !length.is_finite()
            || length < 0.
            || extent.iter().any(|value| !value.is_finite() || *value < 0.)
        {
            return 0;
        }
        let magnitude = direction[0].hypot(direction[1]).hypot(direction[2]);
        if !magnitude.is_finite() || magnitude <= f64::EPSILON {
            return 0;
        }
        let dir = direction.map(|value| value / magnitude);
        let mut reported = 0;
        let mut stack = vec![self.root];
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            let mut expanded = node.bounds;
            expanded.grow_by_vector(extent);
            let Some(hit) = expanded.raycast_normalized(start, dir, length) else {
                continue;
            };
            if let Some(payload) = node.payload {
                if !visit(payload, &node.bounds, hit.entry) {
                    break;
                }
                reported += 1;
            } else {
                stack.push(node.child1);
                stack.push(node.child2);
            }
        }
        reported
    }

    /// Check every child link, stored height and bound for consistency.
    pub fn validate(&self) -> Result<FAABBTreeStats, String> {
        if self.root == NULL_NODE {
            if !self.payload_to_node.is_empty() {
                return Err("AABB tree has payloads without a root".into());
            }
            if self.free.len() != self.nodes.len() {
                return Err("AABB tree has unreachable nodes".into());
            }
            return Ok(FAABBTreeStats {
                nodes: 0,
                leaves: 0,
                height: 0,
                payloads: 0,
            });
        }
        let mut seen = HashSet::new();
        let mut stack = vec![(self.root, NULL_NODE, false)];
        let mut leaves = 0;
        while let Some((index, parent, post_order)) = stack.pop() {
            let node = self
                .nodes
                .get(index)
                .ok_or_else(|| format!("AABB tree node {index} is missing"))?;
            if !post_order {
                if node.parent != parent {
                    return Err(format!("AABB tree node {index} has an invalid parent"));
                }
                if !seen.insert(index) {
                    return Err(format!("AABB tree node {index} is referenced twice"));
                }
                if !node.bounds.is_valid() {
                    return Err(format!("AABB tree node {index} has invalid bounds"));
                }
                if node.is_leaf() {
                    if node.child1 != NULL_NODE || node.child2 != NULL_NODE || node.height != 0 {
                        return Err(format!("AABB tree leaf {index} has invalid links"));
                    }
                    let payload = node
                        .payload
                        .ok_or_else(|| format!("AABB tree leaf {index} lacks a payload"))?;
                    if self.payload_to_node.get(&payload) != Some(&index) {
                        return Err(format!("AABB tree leaf {index} has a stale payload entry"));
                    }
                    leaves += 1;
                } else {
                    if node.child1 == NULL_NODE || node.child2 == NULL_NODE {
                        return Err(format!("AABB tree internal node {index} lacks children"));
                    }
                    let child1 = self.nodes.get(node.child1).ok_or_else(|| {
                        format!("AABB tree node {index} references a missing child")
                    })?;
                    let child2 = self.nodes.get(node.child2).ok_or_else(|| {
                        format!("AABB tree node {index} references a missing child")
                    })?;
                    if !node.bounds.contains(&child1.bounds)
                        || !node.bounds.contains(&child2.bounds)
                    {
                        return Err(format!(
                            "AABB tree node {index} does not contain its children"
                        ));
                    }
                    stack.push((index, parent, true));
                    stack.push((node.child2, index, false));
                    stack.push((node.child1, index, false));
                }
            } else {
                let child1 = self
                    .nodes
                    .get(node.child1)
                    .ok_or_else(|| format!("AABB tree node {index} references a missing child"))?;
                let child2 = self
                    .nodes
                    .get(node.child2)
                    .ok_or_else(|| format!("AABB tree node {index} references a missing child"))?;
                let expected = 1 + child1.height.max(child2.height);
                if node.height != expected {
                    return Err(format!(
                        "AABB tree node {index} has height {} instead of {expected}",
                        node.height
                    ));
                }
            }
        }
        if leaves != self.payload_to_node.len() {
            return Err("AABB tree payload map does not match reachable leaves".into());
        }
        if seen.len() + self.free.len() != self.nodes.len() {
            return Err("AABB tree contains unreachable or double-freed nodes".into());
        }
        if self.free.iter().any(|index| seen.contains(index)) {
            return Err("AABB tree free list contains a reachable node".into());
        }
        let height = self.nodes[self.root].height;
        Ok(FAABBTreeStats {
            nodes: seen.len(),
            leaves,
            height,
            payloads: self.payload_to_node.len(),
        })
    }
}
