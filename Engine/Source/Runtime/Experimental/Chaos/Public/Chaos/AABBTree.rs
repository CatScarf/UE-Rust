use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use ue_core::transform::FVector;

use super::bounding_volume::FAABB3;

/// Sentinel index used by node, leaf and payload-info fields.
pub const INDEX_NONE: usize = usize::MAX;
const DEFAULT_MAX_CHILDREN_IN_LEAF: usize = 12;
const DEFAULT_MAX_TREE_DEPTH: usize = 16;
const DEFAULT_MAX_PAYLOAD_BOUNDS: f64 = 100000.;
const DEFAULT_MAX_DIRTY_ELEMENTS: usize = 10000;
const DYNAMIC_TREE_BOUNDING_BOX_PADDING: f64 = 5.;
const DYNAMIC_TREE_LEAF_CAPACITY: usize = 8;
const DYNAMIC_TREE_LEAF_ENLARGE_PERCENT: f64 = 0.1;

/// Fattening parameters matching the upstream dynamic-tree console variables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FAABBTreeConfig {
    pub dynamic_tree: bool,
    pub max_children_in_leaf: usize,
    pub max_tree_depth: usize,
    pub max_payload_bounds: f64,
    pub dynamic_tree_padding: f64,
    pub dynamic_tree_leaf_capacity: usize,
    pub dynamic_tree_leaf_enlarge_percent: f64,
}

impl Default for FAABBTreeConfig {
    /// Construct the upstream default static-tree configuration.
    fn default() -> Self {
        Self {
            dynamic_tree: false,
            max_children_in_leaf: DEFAULT_MAX_CHILDREN_IN_LEAF,
            max_tree_depth: DEFAULT_MAX_TREE_DEPTH,
            max_payload_bounds: DEFAULT_MAX_PAYLOAD_BOUNDS,
            dynamic_tree_padding: DYNAMIC_TREE_BOUNDING_BOX_PADDING,
            dynamic_tree_leaf_capacity: DYNAMIC_TREE_LEAF_CAPACITY,
            dynamic_tree_leaf_enlarge_percent: DYNAMIC_TREE_LEAF_ENLARGE_PERCENT,
        }
    }
}

impl FAABBTreeConfig {
    /// Construct the upstream dynamic-tree configuration.
    pub fn dynamic() -> Self {
        Self {
            dynamic_tree: true,
            ..Self::default()
        }
    }
}

/// One payload with its source bounds.
#[derive(Clone, Copy)]
pub struct TPayloadBoundsElement<TPayload> {
    pub payload: TPayload,
    pub bounds: FAABB3,
}

/// Leaf bucket holding multiple payload bounds and its cached leaf bounds.
#[derive(Clone)]
pub struct TAABBTreeLeafArray<TPayload> {
    pub elements: Vec<TPayloadBoundsElement<TPayload>>,
    pub bounds: FAABB3,
    pub dirty_leaf: bool,
}

impl<TPayload: Copy + PartialEq> TAABBTreeLeafArray<TPayload> {
    /// Construct a leaf bucket and compute bounds without enlargement.
    pub fn new(elements: Vec<TPayloadBoundsElement<TPayload>>) -> Self {
        let mut leaf = Self {
            elements,
            bounds: FAABB3::empty(),
            dirty_leaf: false,
        };
        leaf.compute_bounds(false, 0.);
        leaf
    }

    /// Recompute the cached leaf bounds with optional dynamic enlargement.
    pub fn compute_bounds(&mut self, dynamic_tree: bool, enlarge_percent: f64) {
        self.bounds = FAABB3::empty();
        for element in &self.elements {
            self.bounds.grow_to_include(&element.bounds);
        }
        if !self.elements.is_empty() && dynamic_tree {
            let extents = self.bounds.extents();
            self.bounds
                .thicken_symmetrically(extents.map(|value| value * enlarge_percent * 0.5));
        }
    }

    /// Append all leaf elements to an output list.
    pub fn gather_elements(&self, out: &mut Vec<TPayloadBoundsElement<TPayload>>) {
        out.extend_from_slice(&self.elements);
    }

    /// Return the number of elements stored in the bucket.
    pub fn get_element_count(&self) -> usize {
        self.elements.len()
    }

    /// Return the number of elements reserved for rebuilds.
    pub fn get_reserve_count(&self) -> usize {
        self.elements.len()
    }

    /// Recompute the cached leaf bounds for subsequent dynamic queries.
    pub fn recompute_bounds(&mut self, dynamic_tree: bool, enlarge_percent: f64) {
        self.compute_bounds(dynamic_tree, enlarge_percent);
    }

    /// Report whether the leaf changed since the last overlap-cache build.
    pub fn is_leaf_dirty(&self) -> bool {
        self.dirty_leaf
    }

    /// Set the leaf dirty flag.
    pub fn set_dirty_state(&mut self, dirty: bool) {
        self.dirty_leaf = dirty;
    }

    /// Remove a payload using swap-removal and mark the leaf dirty.
    pub fn remove_element(&mut self, payload: &TPayload) {
        for index in 0..self.elements.len() {
            if self.elements[index].payload == *payload {
                self.elements.swap_remove(index);
                break;
            }
        }
        self.dirty_leaf = true;
    }

    /// Update one payload's bounds and mark the leaf dirty.
    pub fn update_element(&mut self, payload: &TPayload, new_bounds: FAABB3, has_bounds: bool) {
        if !has_bounds {
            return;
        }
        for element in &mut self.elements {
            if element.payload == *payload {
                element.bounds = new_bounds;
                break;
            }
        }
        self.dirty_leaf = true;
    }

    /// Update one payload's bounds without touching the dirty flag.
    pub fn update_element_without_dirty(&mut self, payload: &TPayload, new_bounds: FAABB3) {
        for element in &mut self.elements {
            if element.payload == *payload {
                element.bounds = new_bounds;
                break;
            }
        }
    }

    /// Append one element to the bucket and mark it dirty.
    pub fn add_element(&mut self, element: TPayloadBoundsElement<TPayload>) {
        self.elements.push(element);
        self.dirty_leaf = true;
    }

    /// Clear every element and reset the leaf dirty flag.
    pub fn reset(&mut self) {
        self.elements.clear();
        self.dirty_leaf = false;
    }
}

/// Binary tree node storing child bounds and either two children or one leaf index.
#[derive(Clone)]
pub struct TAABBTreeNode {
    pub children_bounds: [FAABB3; 2],
    pub children_nodes: [usize; 2],
    pub parent_node: usize,
    pub is_leaf: bool,
    pub dirty_node: bool,
}

impl TAABBTreeNode {
    /// Construct an empty unlinked internal node.
    fn new() -> Self {
        Self {
            children_bounds: [FAABB3::empty(), FAABB3::empty()],
            children_nodes: [INDEX_NONE, INDEX_NONE],
            parent_node: INDEX_NONE,
            is_leaf: false,
            dirty_node: false,
        }
    }
}

/// Storage location of one payload inside the tree.
#[derive(Clone, Copy, Debug)]
pub struct FAABBTreePayloadInfo {
    pub global_payload_idx: usize,
    pub dirty_payload_idx: usize,
    pub leaf_idx: usize,
    pub node_idx: usize,
}

impl FAABBTreePayloadInfo {
    /// Construct an empty payload record.
    fn new() -> Self {
        Self {
            global_payload_idx: INDEX_NONE,
            dirty_payload_idx: INDEX_NONE,
            leaf_idx: INDEX_NONE,
            node_idx: INDEX_NONE,
        }
    }
}

/// Structural statistics produced by tree validation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct FAABBTreeStats {
    pub nodes: usize,
    pub leaves: usize,
    pub payloads: usize,
    pub dirty_elements: usize,
    pub depth: usize,
}

/// Node and leaf indices returned by leaf insertion.
struct FNodeAndLeafIndices {
    node_idx: usize,
    leaf_idx: usize,
}

/// Spatial AABB tree matching Chaos TAABBTree's flat node and leaf storage.
pub struct TAABBTree<TPayload>
where
    TPayload: Copy + Eq + Hash,
{
    config: FAABBTreeConfig,
    nodes: Vec<TAABBTreeNode>,
    leaves: Vec<TAABBTreeLeafArray<TPayload>>,
    dirty_elements: Vec<TPayloadBoundsElement<TPayload>>,
    global_payloads: Vec<TPayloadBoundsElement<TPayload>>,
    payload_to_info: HashMap<TPayload, FAABBTreePayloadInfo>,
    root_node: usize,
    first_free_internal_node: usize,
    first_free_leaf_node: usize,
    num_dirty_payloads: usize,
    num_leaf_removals: usize,
    should_rebuild: bool,
}

/// Default tree keyed by payload indices for Chaos spatial acceleration callers.
pub type FAABBTree = TAABBTree<usize>;

impl<TPayload> Default for TAABBTree<TPayload>
where
    TPayload: Copy + Eq + Hash,
{
    /// Construct an empty static tree with default configuration.
    fn default() -> Self {
        Self::new()
    }
}

impl<TPayload> TAABBTree<TPayload>
where
    TPayload: Copy + Eq + Hash,
{
    /// Construct an empty static tree with upstream default configuration.
    pub fn new() -> Self {
        Self::empty(FAABBTreeConfig::default())
    }

    /// Construct an empty tree with validated configuration values.
    pub fn with_config(config: FAABBTreeConfig) -> Result<Self, String> {
        if config.max_children_in_leaf == 0
            || !config.max_payload_bounds.is_finite()
            || config.max_payload_bounds <= 0.
            || !config.dynamic_tree_padding.is_finite()
            || config.dynamic_tree_padding < 0.
            || config.dynamic_tree_leaf_capacity == 0
            || !config.dynamic_tree_leaf_enlarge_percent.is_finite()
            || config.dynamic_tree_leaf_enlarge_percent < 0.
        {
            return Err("Invalid AABB tree configuration".into());
        }
        Ok(Self::empty(config))
    }

    /// Construct an empty dynamic tree with default upstream capacity values.
    pub fn dynamic() -> Result<Self, String> {
        Self::with_config(FAABBTreeConfig::dynamic())
    }

    /// Allocate the tree arrays for one configuration.
    fn empty(config: FAABBTreeConfig) -> Self {
        Self {
            config,
            nodes: Vec::new(),
            leaves: Vec::new(),
            dirty_elements: Vec::new(),
            global_payloads: Vec::new(),
            payload_to_info: HashMap::new(),
            root_node: INDEX_NONE,
            first_free_internal_node: INDEX_NONE,
            first_free_leaf_node: INDEX_NONE,
            num_dirty_payloads: 0,
            num_leaf_removals: 0,
            should_rebuild: true,
        }
    }

    /// Build a static tree by partitioning elements by center variance.
    pub fn build(items: impl IntoIterator<Item = (TPayload, FAABB3)>) -> Result<Self, String> {
        let mut tree = Self::with_config(FAABBTreeConfig::default())?;
        let elements = items
            .into_iter()
            .map(|(payload, bounds)| TPayloadBoundsElement { payload, bounds })
            .collect();
        tree.generate_tree(elements);
        Ok(tree)
    }

    /// Build a dynamic tree by inserting elements through UpdateElement.
    pub fn build_dynamic(
        items: impl IntoIterator<Item = (TPayload, FAABB3)>,
    ) -> Result<Self, String> {
        let mut tree = Self::with_config(FAABBTreeConfig::dynamic())?;
        for (payload, bounds) in items {
            tree.update_element(payload, bounds, true);
        }
        Ok(tree)
    }

    /// Return the active configuration.
    pub fn config(&self) -> FAABBTreeConfig {
        self.config
    }

    /// Remove every stored element and free list entry.
    pub fn reset(&mut self) {
        self.nodes.clear();
        self.leaves.clear();
        self.dirty_elements.clear();
        self.global_payloads.clear();
        self.payload_to_info.clear();
        self.root_node = INDEX_NONE;
        self.first_free_internal_node = INDEX_NONE;
        self.first_free_leaf_node = INDEX_NONE;
        self.num_dirty_payloads = 0;
        self.num_leaf_removals = 0;
        self.should_rebuild = true;
    }

    /// Remove every stored element and free list entry.
    pub fn clear(&mut self) {
        self.reset();
    }

    /// Count payloads currently known to the tree.
    pub fn len(&self) -> usize {
        self.payload_to_info.len()
    }

    /// Report whether the tree stores no payloads.
    pub fn is_empty(&self) -> bool {
        self.payload_to_info.is_empty()
    }

    /// Report whether a payload exists in any tree storage.
    pub fn contains(&self, payload: &TPayload) -> bool {
        self.payload_to_info.contains_key(payload)
    }

    /// Count the dirty elements waiting for a static rebuild.
    pub fn num_dirty_elements(&self) -> usize {
        self.dirty_elements.len()
    }

    /// Count the dirty payload records tracked by the tree.
    pub fn num_dirty_payloads(&self) -> usize {
        self.num_dirty_payloads
    }

    /// Count leaf removals since the last static rebuild.
    pub fn num_leaf_removals(&self) -> usize {
        self.num_leaf_removals
    }

    /// Report whether a rebuild is pending.
    pub fn should_rebuild(&self) -> bool {
        self.should_rebuild
    }

    /// Clear the pending rebuild flag.
    pub fn clear_should_rebuild(&mut self) {
        self.should_rebuild = false;
    }

    /// Build the static hierarchy using Welford center statistics and variance splitting.
    fn generate_tree(&mut self, elements: Vec<TPayloadBoundsElement<TPayload>>) {
        self.reset();
        let mut build_elements = Vec::new();
        for element in elements {
            let bounds = element.bounds;
            let valid = bounds.is_valid();
            let max_extent = bounds.extents().into_iter().fold(0., f64::max);
            if valid && max_extent <= self.config.max_payload_bounds {
                build_elements.push(element);
            } else {
                let global_bounds = if valid { bounds } else { FAABB3::full() };
                let index = self.global_payloads.len();
                let mut info = FAABBTreePayloadInfo::new();
                info.global_payload_idx = index;
                self.payload_to_info.insert(element.payload, info);
                self.global_payloads.push(TPayloadBoundsElement {
                    payload: element.payload,
                    bounds: global_bounds,
                });
            }
        }
        if build_elements.is_empty() {
            self.should_rebuild = true;
            return;
        }
        self.nodes.push(TAABBTreeNode::new());
        build_static_node(
            &self.config,
            build_elements,
            0,
            0,
            &mut self.nodes,
            &mut self.leaves,
            &mut self.payload_to_info,
        );
        self.should_rebuild = true;
    }

    /// Gather every live element from dirty, global and leaf storage.
    fn gather_all_elements(&self) -> Vec<TPayloadBoundsElement<TPayload>> {
        let mut all = Vec::new();
        all.extend_from_slice(&self.dirty_elements);
        all.extend_from_slice(&self.global_payloads);
        for leaf in &self.leaves {
            leaf.gather_elements(&mut all);
        }
        all
    }

    /// Rebuild a static tree from all current elements.
    pub fn reoptimize_tree(&mut self) -> Result<(), String> {
        if self.config.dynamic_tree {
            return Err("ReoptimizeTree requires a static AABB tree".into());
        }
        let elements = self.gather_all_elements();
        let mut tree = Self::with_config(FAABBTreeConfig::default())?;
        tree.generate_tree(elements);
        *self = tree;
        self.should_rebuild = true;
        Ok(())
    }

    /// Borrow the node array for diagnostics.
    pub fn nodes(&self) -> &[TAABBTreeNode] {
        &self.nodes
    }

    /// Borrow the leaf bucket array for diagnostics.
    pub fn leaves(&self) -> &[TAABBTreeLeafArray<TPayload>] {
        &self.leaves
    }

    /// Return the dynamic root node index or the no-root sentinel.
    pub fn root_node(&self) -> usize {
        self.root_node
    }

    /// Compute the effective subtree bounds of one node.
    fn node_bounds(&self, node_idx: usize) -> FAABB3 {
        let Some(node) = self.nodes.get(node_idx) else {
            return FAABB3::empty();
        };
        if node.is_leaf {
            if self.config.dynamic_tree {
                node.children_bounds[0]
            } else {
                self.leaves
                    .get(node.children_nodes[0])
                    .map(|leaf| leaf.bounds)
                    .unwrap_or_else(FAABB3::empty)
            }
        } else {
            node.children_bounds[0].union(&node.children_bounds[1])
        }
    }

    /// Return the bounds covering the whole tree when known.
    pub fn root_bounds(&self) -> Option<FAABB3> {
        if self.config.dynamic_tree {
            if self.root_node == INDEX_NONE {
                None
            } else {
                Some(self.node_bounds(self.root_node))
            }
        } else if self.nodes.is_empty() {
            None
        } else {
            Some(self.node_bounds(0))
        }
    }

    /// Look up the current bounds stored for one payload.
    pub fn get_bounds(&self, payload: &TPayload) -> Option<FAABB3> {
        let info = *self.payload_to_info.get(payload)?;
        let find = |leaf: &TAABBTreeLeafArray<TPayload>| {
            leaf.elements
                .iter()
                .find(|element| element.payload == *payload)
                .map(|element| element.bounds)
        };
        if info.leaf_idx != INDEX_NONE {
            return self.leaves.get(info.leaf_idx).and_then(find);
        }
        if info.dirty_payload_idx != INDEX_NONE {
            return self
                .dirty_elements
                .get(info.dirty_payload_idx)
                .map(|element| element.bounds);
        }
        if info.global_payload_idx != INDEX_NONE {
            return self
                .global_payloads
                .get(info.global_payload_idx)
                .map(|element| element.bounds);
        }
        None
    }

    /// Allocate an internal node from the free list or append a new slot.
    fn allocate_internal_node(&mut self) -> usize {
        let allocated = self.first_free_internal_node;
        if allocated != INDEX_NONE {
            self.first_free_internal_node = self.nodes[allocated].children_nodes[1];
            self.nodes[allocated] = TAABBTreeNode::new();
            return allocated;
        }
        self.nodes.push(TAABBTreeNode::new());
        self.nodes.len() - 1
    }

    /// Allocate or reuse a leaf node and its leaf bucket, returning both indices.
    fn allocate_leaf_node_and_leaf(
        &mut self,
        payload: TPayload,
        new_bounds: FAABB3,
    ) -> FNodeAndLeafIndices {
        let element = TPayloadBoundsElement {
            payload,
            bounds: new_bounds,
        };
        let (node_idx, leaf_idx) = if self.first_free_leaf_node != INDEX_NONE {
            let node_idx = self.first_free_leaf_node;
            self.first_free_leaf_node = self.nodes[node_idx].children_nodes[1];
            let leaf_idx = self.nodes[node_idx].children_nodes[0];
            if let Some(leaf) = self.leaves.get_mut(leaf_idx) {
                leaf.add_element(element);
                leaf.recompute_bounds(
                    self.config.dynamic_tree,
                    self.config.dynamic_tree_leaf_enlarge_percent,
                );
            }
            (node_idx, leaf_idx)
        } else {
            let leaf_idx = self.leaves.len();
            let node_idx = self.nodes.len();
            let mut node = TAABBTreeNode::new();
            node.children_nodes[0] = leaf_idx;
            node.is_leaf = true;
            self.nodes.push(node);
            self.leaves.push(TAABBTreeLeafArray::new(vec![element]));
            (node_idx, leaf_idx)
        };
        if let Some(node) = self.nodes.get_mut(node_idx) {
            let mut expanded = new_bounds;
            expanded.thicken(self.config.dynamic_tree_padding);
            node.children_bounds[0] = expanded;
            node.parent_node = INDEX_NONE;
            node.is_leaf = true;
        }
        FNodeAndLeafIndices { node_idx, leaf_idx }
    }

    /// Return one internal node slot to the free list.
    fn deallocate_internal_node(&mut self, node_idx: usize) {
        if let Some(node) = self.nodes.get_mut(node_idx) {
            node.children_nodes[1] = self.first_free_internal_node;
        }
        self.first_free_internal_node = node_idx;
    }

    /// Reset and free one leaf bucket slot.
    fn deallocate_leaf_node(&mut self, node_idx: usize) {
        let leaf_idx = self.nodes.get(node_idx).map(|node| node.children_nodes[0]);
        if let Some(leaf) = leaf_idx.and_then(|index| self.leaves.get_mut(index)) {
            leaf.reset();
        }
        if let Some(node) = self.nodes.get_mut(node_idx) {
            node.children_nodes[1] = self.first_free_leaf_node;
        }
        self.first_free_leaf_node = node_idx;
    }

    /// Determine whether a non-root node is child zero or child one of its parent.
    fn which_child_am_i(&self, node_idx: usize) -> usize {
        let parent = self.nodes[node_idx].parent_node;
        if parent != INDEX_NONE && self.nodes[parent].children_nodes[0] == node_idx {
            0
        } else {
            1
        }
    }

    /// Return the sibling-child slot of one node.
    fn get_sibling_index(&self, node_idx: usize) -> usize {
        self.which_child_am_i(node_idx) ^ 1
    }

    /// Find the best insertion sibling using the upstream priority queue traversal.
    fn find_best_sibling(&self, in_new_bounds: FAABB3) -> (usize, bool) {
        let mut new_bounds = in_new_bounds;
        new_bounds.thicken(self.config.dynamic_tree_padding);
        let new_bounds_area = new_bounds.area();
        let mut priority_q: Vec<(usize, f64)> = Vec::new();
        let root = self.root_node;
        let root_node = &self.nodes[root];
        let mut working = new_bounds;
        working.grow_to_include(&root_node.children_bounds[0]);
        if !root_node.is_leaf {
            working.grow_to_include(&root_node.children_bounds[1]);
        }
        let mut best_sibling_idx = root;
        let mut best_cost = working.area();
        let mut add_to_leaf = false;
        priority_q.push((root, 0.));
        let mut queue_index = 0;
        while queue_index < priority_q.len() {
            let (node_idx, sum_delta_cost) = priority_q[queue_index];
            queue_index += 1;
            let node = &self.nodes[node_idx];
            let mut working = node.children_bounds[0];
            if !node.is_leaf {
                working.grow_to_include(&node.children_bounds[1]);
            }
            let test_sibling_area = working.area();
            let leaf_index = node.children_nodes[0];
            let is_leaf = node.is_leaf;
            let child_node_0 = node.children_nodes[0];
            let child_node_1 = node.children_nodes[1];
            working.grow_to_include(&new_bounds);
            let new_potential_node_area = working.area();
            let fits_in_leaf = is_leaf
                && self.leaves.get(leaf_index).is_none_or(|leaf| {
                    leaf.get_element_count() < self.config.dynamic_tree_leaf_capacity
                });
            let cost_for_choosing_node = new_potential_node_area + sum_delta_cost;
            let new_delta_cost = new_potential_node_area - test_sibling_area;
            if cost_for_choosing_node < best_cost {
                best_cost = cost_for_choosing_node;
                best_sibling_idx = node_idx;
                add_to_leaf = fits_in_leaf;
            }
            let new_cost = new_delta_cost + sum_delta_cost;
            let child_cost_lower_bound = new_bounds_area + new_cost;
            if !is_leaf && child_cost_lower_bound < best_cost {
                priority_q.push((child_node_0, new_cost));
                priority_q.push((child_node_1, new_cost));
            }
        }
        (best_sibling_idx, add_to_leaf)
    }

    /// Rotate one grandchild with its aunt when the surface-area cost decreases.
    fn rotate_node(&mut self, node_idx: usize) {
        if self.nodes.get(node_idx).is_none_or(|node| node.is_leaf) {
            return;
        }
        let mut best_grandchild = INDEX_NONE;
        let mut best_aunt = INDEX_NONE;
        let mut best_delta_cost = 0.;
        for aunt_local in 0..2 {
            let aunt = self.nodes[node_idx].children_nodes[aunt_local];
            let mother = self.nodes[node_idx].children_nodes[aunt_local ^ 1];
            if self.nodes[mother].is_leaf {
                continue;
            }
            let mother_children = self.nodes[mother].children_nodes;
            for &grandchild in &mother_children {
                let sibling_local = self.get_sibling_index(grandchild);
                let mut new_mother_bounds = self.nodes[node_idx].children_bounds[aunt_local];
                new_mother_bounds
                    .grow_to_include(&self.nodes[mother].children_bounds[sibling_local]);
                let without_rotation = self.nodes[node_idx].children_bounds[aunt_local ^ 1].area();
                let with_rotation = new_mother_bounds.area();
                let delta_cost = with_rotation - without_rotation;
                if delta_cost < best_delta_cost {
                    best_delta_cost = delta_cost;
                    best_aunt = aunt;
                    best_grandchild = grandchild;
                }
            }
        }
        if best_grandchild == INDEX_NONE {
            return;
        }
        let aunt_local_child_idx = self.which_child_am_i(best_aunt);
        let grandchild_local_child_idx = self.which_child_am_i(best_grandchild);
        let mother_of_best_grandchild = self.nodes[best_grandchild].parent_node;
        self.nodes[node_idx].children_nodes[aunt_local_child_idx] = best_grandchild;
        self.nodes[best_grandchild].parent_node = node_idx;
        self.nodes[best_aunt].parent_node = mother_of_best_grandchild;
        self.nodes[mother_of_best_grandchild].children_nodes[grandchild_local_child_idx] =
            best_aunt;
        let aunt_bounds = self.nodes[node_idx].children_bounds[aunt_local_child_idx];
        self.nodes[node_idx].children_bounds[aunt_local_child_idx] =
            self.nodes[mother_of_best_grandchild].children_bounds[grandchild_local_child_idx];
        self.nodes[mother_of_best_grandchild].children_bounds[grandchild_local_child_idx] =
            aunt_bounds;
        let mother_bounds = self.nodes[mother_of_best_grandchild].children_bounds[0]
            .union(&self.nodes[mother_of_best_grandchild].children_bounds[1]);
        self.nodes[node_idx].children_bounds[aunt_local_child_idx ^ 1] = mother_bounds;
    }

    /// Insert one payload into the dynamic tree, growing leaf buckets when possible.
    fn insert_leaf(&mut self, payload: TPayload, new_bounds: FAABB3) -> FNodeAndLeafIndices {
        if self.root_node == INDEX_NONE {
            let indices = self.allocate_leaf_node_and_leaf(payload, new_bounds);
            self.root_node = indices.node_idx;
            return indices;
        }
        let (best_sibling, add_to_leaf) = self.find_best_sibling(new_bounds);
        if add_to_leaf {
            let leaf_idx = self.nodes[best_sibling].children_nodes[0];
            if let Some(leaf) = self.leaves.get_mut(leaf_idx) {
                leaf.add_element(TPayloadBoundsElement {
                    payload,
                    bounds: new_bounds,
                });
                leaf.recompute_bounds(
                    self.config.dynamic_tree,
                    self.config.dynamic_tree_leaf_enlarge_percent,
                );
                let mut expanded = leaf.bounds;
                expanded.thicken(self.config.dynamic_tree_padding);
                self.nodes[best_sibling].children_bounds[0] = expanded;
            }
            self.update_ancestor_bounds(best_sibling, true);
            return FNodeAndLeafIndices {
                node_idx: best_sibling,
                leaf_idx,
            };
        }
        let new_leaf = self.allocate_leaf_node_and_leaf(payload, new_bounds);
        let old_parent = self.nodes[best_sibling].parent_node;
        let best_sibling_child_index = if old_parent == INDEX_NONE {
            INDEX_NONE
        } else {
            self.which_child_am_i(best_sibling)
        };
        let best_sibling_bounds = self.node_bounds(best_sibling);
        let new_leaf_bounds = self.nodes[new_leaf.node_idx].children_bounds[0];
        let new_parent = self.allocate_internal_node();
        {
            let parent = &mut self.nodes[new_parent];
            parent.parent_node = old_parent;
            parent.children_nodes[0] = best_sibling;
            parent.children_nodes[1] = new_leaf.node_idx;
            parent.children_bounds[0] = best_sibling_bounds;
            parent.children_bounds[1] = new_leaf_bounds;
            parent.is_leaf = false;
        }
        if old_parent == INDEX_NONE {
            self.root_node = new_parent;
        } else {
            self.nodes[old_parent].children_nodes[best_sibling_child_index] = new_parent;
        }
        self.nodes[best_sibling].parent_node = new_parent;
        self.nodes[new_leaf.node_idx].parent_node = new_parent;
        self.update_ancestor_bounds(new_parent, true);
        new_leaf
    }

    /// Propagate child bounds and optional rotations toward the root.
    fn update_ancestor_bounds(&mut self, node_idx: usize, do_rotation: bool) {
        let mut current = node_idx;
        let mut parent = self.nodes[current].parent_node;
        while parent != INDEX_NONE {
            let child_index = self.which_child_am_i(current);
            let child_bounds = self.node_bounds(current);
            self.nodes[parent].children_bounds[child_index] = child_bounds;
            if do_rotation {
                self.rotate_node(parent);
            }
            current = parent;
            parent = self.nodes[current].parent_node;
        }
    }

    /// Remove one leaf node, compacting the hierarchy through its sibling.
    fn remove_leaf_node(&mut self, leaf_node_idx: usize, payload: &TPayload) {
        let leaf_idx = self.nodes[leaf_node_idx].children_nodes[0];
        let leaf_count = self
            .leaves
            .get(leaf_idx)
            .map_or(0, |leaf| leaf.get_element_count());
        if leaf_count > 1 {
            if let Some(leaf) = self.leaves.get_mut(leaf_idx) {
                leaf.remove_element(payload);
                leaf.recompute_bounds(
                    self.config.dynamic_tree,
                    self.config.dynamic_tree_leaf_enlarge_percent,
                );
                let mut expanded = leaf.bounds;
                expanded.thicken(self.config.dynamic_tree_padding);
                self.nodes[leaf_node_idx].children_bounds[0] = expanded;
            }
            self.update_ancestor_bounds(leaf_node_idx, false);
            return;
        }
        if let Some(leaf) = self.leaves.get_mut(leaf_idx) {
            leaf.remove_element(payload);
        }
        let parent = self.nodes[leaf_node_idx].parent_node;
        if parent != INDEX_NONE {
            let grand_parent = self.nodes[parent].parent_node;
            let sibling_local = self.get_sibling_index(leaf_node_idx);
            let sibling_node = self.nodes[parent].children_nodes[sibling_local];
            if grand_parent != INDEX_NONE {
                let child_local = self.which_child_am_i(parent);
                self.nodes[grand_parent].children_nodes[child_local] = sibling_node;
            } else {
                self.root_node = sibling_node;
            }
            self.nodes[sibling_node].parent_node = grand_parent;
            self.update_ancestor_bounds(sibling_node, false);
            self.deallocate_internal_node(parent);
        } else {
            self.root_node = INDEX_NONE;
        }
        self.deallocate_leaf_node(leaf_node_idx);
    }

    /// Remove a global payload slot and fix the moved payload's record.
    fn remove_global_at(&mut self, index: usize) {
        if index >= self.global_payloads.len() {
            return;
        }
        self.global_payloads.swap_remove(index);
        if let Some(moved) = self.global_payloads.get(index)
            && let Some(info) = self.payload_to_info.get_mut(&moved.payload)
        {
            info.global_payload_idx = index;
        }
    }

    /// Remove a dirty element slot and fix the moved payload's record.
    fn remove_dirty_at(&mut self, index: usize) {
        if index >= self.dirty_elements.len() {
            return;
        }
        self.dirty_elements.swap_remove(index);
        if let Some(moved) = self.dirty_elements.get(index)
            && let Some(info) = self.payload_to_info.get_mut(&moved.payload)
        {
            info.dirty_payload_idx = index;
        }
    }

    /// Update or add one payload through the upstream state machine.
    pub fn update_element(
        &mut self,
        payload: TPayload,
        new_bounds: FAABB3,
        mut has_bounds: bool,
    ) -> bool {
        let mut bounds = new_bounds;
        if has_bounds && !bounds.is_valid() {
            has_bounds = false;
            bounds = FAABB3::full();
        }
        let mut existed = true;
        let mut info = match self.payload_to_info.get(&payload).copied() {
            Some(info) => info,
            None => {
                existed = false;
                FAABBTreePayloadInfo::new()
            }
        };
        if info.leaf_idx != INDEX_NONE {
            if has_bounds {
                let contains = if self.config.dynamic_tree {
                    self.nodes
                        .get(info.node_idx)
                        .is_some_and(|node| node.children_bounds[0].contains(&bounds))
                } else {
                    self.leaves
                        .get(info.leaf_idx)
                        .is_some_and(|leaf| leaf.bounds.contains(&bounds))
                };
                if contains {
                    if let Some(leaf) = self.leaves.get_mut(info.leaf_idx) {
                        leaf.update_element(&payload, bounds, has_bounds);
                    }
                    return existed;
                }
            }
            if self.config.dynamic_tree {
                self.remove_leaf_node(info.node_idx, &payload);
            } else if let Some(leaf) = self.leaves.get_mut(info.leaf_idx) {
                leaf.remove_element(&payload);
                self.num_leaf_removals += 1;
            }
            info.leaf_idx = INDEX_NONE;
            info.node_idx = INDEX_NONE;
            self.should_rebuild = true;
        }
        self.should_rebuild = true;
        let mut too_big = false;
        if has_bounds {
            let max_extent = bounds.extents().into_iter().fold(0., f64::max);
            if max_extent > self.config.max_payload_bounds {
                too_big = true;
                has_bounds = false;
            }
        }
        if has_bounds {
            if info.dirty_payload_idx == INDEX_NONE {
                if self.config.dynamic_tree {
                    let indices = self.insert_leaf(payload, bounds);
                    info.node_idx = indices.node_idx;
                    info.leaf_idx = indices.leaf_idx;
                } else {
                    let index = self.dirty_elements.len();
                    self.dirty_elements
                        .push(TPayloadBoundsElement { payload, bounds });
                    info.dirty_payload_idx = index;
                    self.num_dirty_payloads += 1;
                }
            } else {
                let index = info.dirty_payload_idx;
                if let Some(element) = self.dirty_elements.get_mut(index) {
                    element.bounds = bounds;
                }
            }
            if info.global_payload_idx != INDEX_NONE {
                let index = info.global_payload_idx;
                self.remove_global_at(index);
                info.global_payload_idx = INDEX_NONE;
            }
        } else {
            let global_bounds = if too_big { bounds } else { FAABB3::full() };
            if info.global_payload_idx == INDEX_NONE {
                let index = self.global_payloads.len();
                self.global_payloads.push(TPayloadBoundsElement {
                    payload,
                    bounds: global_bounds,
                });
                info.global_payload_idx = index;
            } else if let Some(element) = self.global_payloads.get_mut(info.global_payload_idx) {
                element.bounds = global_bounds;
            }
            if info.dirty_payload_idx != INDEX_NONE {
                let index = info.dirty_payload_idx;
                self.remove_dirty_at(index);
                info.dirty_payload_idx = INDEX_NONE;
                self.num_dirty_payloads = self.num_dirty_payloads.saturating_sub(1);
            }
        }
        self.payload_to_info.insert(payload, info);
        if !self.config.dynamic_tree
            && self.dirty_elements.len() > DEFAULT_MAX_DIRTY_ELEMENTS
            && let Err(error) = self.reoptimize_tree()
        {
            let _ = error;
        }
        existed
    }

    /// Insert a new payload, rejecting duplicate payloads and invalid bounds.
    pub fn insert(&mut self, payload: TPayload, bounds: FAABB3) -> Result<(), String> {
        if self.payload_to_info.contains_key(&payload) {
            return Err("AABB tree already contains the payload".into());
        }
        if !bounds.is_valid() {
            return Err(format!("Invalid AABB tree bounds {bounds:?}"));
        }
        self.update_element(payload, bounds, true);
        Ok(())
    }

    /// Update or add a payload and report whether it previously existed.
    pub fn update(&mut self, payload: TPayload, bounds: FAABB3) -> Result<bool, String> {
        if !bounds.is_valid() {
            return Err(format!("Invalid updated AABB tree bounds {bounds:?}"));
        }
        Ok(self.update_element(payload, bounds, true))
    }

    /// Remove one payload and report whether it existed.
    pub fn remove_element(&mut self, payload: &TPayload) -> bool {
        let Some(info) = self.payload_to_info.remove(payload) else {
            return false;
        };
        if info.global_payload_idx != INDEX_NONE {
            self.remove_global_at(info.global_payload_idx);
        } else if info.dirty_payload_idx != INDEX_NONE {
            self.remove_dirty_at(info.dirty_payload_idx);
            self.num_dirty_payloads = self.num_dirty_payloads.saturating_sub(1);
        } else if info.leaf_idx != INDEX_NONE {
            if self.config.dynamic_tree {
                self.remove_leaf_node(info.node_idx, payload);
            } else if let Some(leaf) = self.leaves.get_mut(info.leaf_idx) {
                leaf.remove_element(payload);
                self.num_leaf_removals += 1;
            }
        }
        self.should_rebuild = true;
        true
    }

    /// Remove one payload through the tree facade.
    pub fn remove(&mut self, payload: &TPayload) -> bool {
        self.remove_element(payload)
    }

    /// Report every payload whose stored bounds overlap a query AABB.
    pub fn overlap(
        &self,
        query: &FAABB3,
        mut visit: impl FnMut(TPayload, &FAABB3) -> bool,
    ) -> usize {
        if !query.is_valid() {
            return 0;
        }
        let mut reported = 0;
        for element in &self.global_payloads {
            if element.bounds.intersects(query) {
                if !visit(element.payload, &element.bounds) {
                    return reported;
                }
                reported += 1;
            }
        }
        if !self.config.dynamic_tree {
            for element in &self.dirty_elements {
                if element.bounds.intersects(query) {
                    if !visit(element.payload, &element.bounds) {
                        return reported;
                    }
                    reported += 1;
                }
            }
        }
        let start = if self.config.dynamic_tree {
            self.root_node
        } else if self.nodes.is_empty() {
            INDEX_NONE
        } else {
            0
        };
        if start == INDEX_NONE {
            return reported;
        }
        let mut stack = vec![start];
        while let Some(node_idx) = stack.pop() {
            let node = &self.nodes[node_idx];
            if node.is_leaf {
                let Some(leaf) = self.leaves.get(node.children_nodes[0]) else {
                    continue;
                };
                for element in &leaf.elements {
                    if element.bounds.intersects(query) {
                        if !visit(element.payload, &element.bounds) {
                            return reported;
                        }
                        reported += 1;
                    }
                }
            } else {
                for child in 0..2 {
                    if node.children_bounds[child].intersects(query) {
                        stack.push(node.children_nodes[child]);
                    }
                }
            }
        }
        reported
    }

    /// Report every payload whose stored bounds a finite ray can reach.
    pub fn raycast(
        &self,
        start_point: FVector,
        direction: FVector,
        length: f64,
        mut visit: impl FnMut(TPayload, &FAABB3, f64) -> bool,
    ) -> usize {
        if !length.is_finite() || length < 0. || !start_point.iter().all(|value| value.is_finite())
        {
            return 0;
        }
        let magnitude = direction[0].hypot(direction[1]).hypot(direction[2]);
        if !magnitude.is_finite() || magnitude <= f64::EPSILON {
            return 0;
        }
        let dir = direction.map(|value| value / magnitude);
        let mut reported = 0;
        for element in &self.global_payloads {
            if let Some(hit) = element.bounds.raycast_normalized(start_point, dir, length) {
                if !visit(element.payload, &element.bounds, hit.entry) {
                    return reported;
                }
                reported += 1;
            }
        }
        if !self.config.dynamic_tree {
            for element in &self.dirty_elements {
                if let Some(hit) = element.bounds.raycast_normalized(start_point, dir, length) {
                    if !visit(element.payload, &element.bounds, hit.entry) {
                        return reported;
                    }
                    reported += 1;
                }
            }
        }
        let start = if self.config.dynamic_tree {
            self.root_node
        } else if self.nodes.is_empty() {
            INDEX_NONE
        } else {
            0
        };
        if start == INDEX_NONE {
            return reported;
        }
        let mut stack = vec![(start, 0.)];
        while let Some((node_idx, toi)) = stack.pop() {
            if toi > length {
                continue;
            }
            let node = &self.nodes[node_idx];
            if node.is_leaf {
                let Some(leaf) = self.leaves.get(node.children_nodes[0]) else {
                    continue;
                };
                for element in &leaf.elements {
                    if let Some(hit) = element.bounds.raycast_normalized(start_point, dir, length) {
                        if !visit(element.payload, &element.bounds, hit.entry) {
                            return reported;
                        }
                        reported += 1;
                    }
                }
            } else {
                let entry0 = node.children_bounds[0].raycast_normalized(start_point, dir, length);
                let entry1 = node.children_bounds[1].raycast_normalized(start_point, dir, length);
                let child0 = node.children_nodes[0];
                let child1 = node.children_nodes[1];
                match (entry0, entry1) {
                    (Some(first), Some(second)) => {
                        if second.entry > first.entry {
                            stack.push((child1, second.entry));
                            stack.push((child0, first.entry));
                        } else {
                            stack.push((child0, first.entry));
                            stack.push((child1, second.entry));
                        }
                    }
                    (Some(first), None) => stack.push((child0, first.entry)),
                    (None, Some(second)) => stack.push((child1, second.entry)),
                    (None, None) => {}
                }
            }
        }
        reported
    }

    /// Report every payload whose bounds expanded by an extent intersect the sweep.
    pub fn sweep(
        &self,
        start_point: FVector,
        direction: FVector,
        extent: FVector,
        length: f64,
        mut visit: impl FnMut(TPayload, &FAABB3, f64) -> bool,
    ) -> usize {
        if !length.is_finite()
            || length < 0.
            || !start_point.iter().all(|value| value.is_finite())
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
        for element in &self.global_payloads {
            let mut expanded = element.bounds;
            expanded.grow_by_vector(extent);
            if let Some(hit) = expanded.raycast_normalized(start_point, dir, length) {
                if !visit(element.payload, &element.bounds, hit.entry) {
                    return reported;
                }
                reported += 1;
            }
        }
        if !self.config.dynamic_tree {
            for element in &self.dirty_elements {
                let mut expanded = element.bounds;
                expanded.grow_by_vector(extent);
                if let Some(hit) = expanded.raycast_normalized(start_point, dir, length) {
                    if !visit(element.payload, &element.bounds, hit.entry) {
                        return reported;
                    }
                    reported += 1;
                }
            }
        }
        let start = if self.config.dynamic_tree {
            self.root_node
        } else if self.nodes.is_empty() {
            INDEX_NONE
        } else {
            0
        };
        if start == INDEX_NONE {
            return reported;
        }
        let mut stack = vec![(start, 0.)];
        while let Some((node_idx, toi)) = stack.pop() {
            if toi > length {
                continue;
            }
            let node = &self.nodes[node_idx];
            if node.is_leaf {
                let Some(leaf) = self.leaves.get(node.children_nodes[0]) else {
                    continue;
                };
                for element in &leaf.elements {
                    let mut expanded = element.bounds;
                    expanded.grow_by_vector(extent);
                    if let Some(hit) = expanded.raycast_normalized(start_point, dir, length) {
                        if !visit(element.payload, &element.bounds, hit.entry) {
                            return reported;
                        }
                        reported += 1;
                    }
                }
            } else {
                let mut bounds0 = node.children_bounds[0];
                bounds0.grow_by_vector(extent);
                let mut bounds1 = node.children_bounds[1];
                bounds1.grow_by_vector(extent);
                let entry0 = bounds0.raycast_normalized(start_point, dir, length);
                let entry1 = bounds1.raycast_normalized(start_point, dir, length);
                let child0 = node.children_nodes[0];
                let child1 = node.children_nodes[1];
                match (entry0, entry1) {
                    (Some(first), Some(second)) => {
                        if second.entry > first.entry {
                            stack.push((child1, second.entry));
                            stack.push((child0, first.entry));
                        } else {
                            stack.push((child0, first.entry));
                            stack.push((child1, second.entry));
                        }
                    }
                    (Some(first), None) => stack.push((child0, first.entry)),
                    (None, Some(second)) => stack.push((child1, second.entry)),
                    (None, None) => {}
                }
            }
        }
        reported
    }

    /// Validate node links, child bounds, payload records and bucket contents.
    pub fn validate(&self) -> Result<FAABBTreeStats, String> {
        let start = if self.config.dynamic_tree {
            self.root_node
        } else if self.nodes.is_empty() {
            INDEX_NONE
        } else {
            0
        };
        let mut seen = HashSet::new();
        let mut stack = Vec::new();
        if start != INDEX_NONE {
            stack.push((start, INDEX_NONE, 1_usize));
        }
        let mut leaves = 0;
        let mut payloads_in_leaves = 0;
        let mut depth = 0;
        while let Some((node_idx, expected_parent, node_depth)) = stack.pop() {
            let node = self
                .nodes
                .get(node_idx)
                .ok_or_else(|| format!("AABB tree node {node_idx} is missing"))?;
            if !seen.insert(node_idx) {
                return Err(format!("AABB tree node {node_idx} is referenced twice"));
            }
            if self.config.dynamic_tree && node.parent_node != expected_parent {
                return Err(format!("AABB tree node {node_idx} has an invalid parent"));
            }
            depth = depth.max(node_depth);
            if node.is_leaf {
                let leaf_idx = node.children_nodes[0];
                let leaf = self.leaves.get(leaf_idx).ok_or_else(|| {
                    format!("AABB tree node {node_idx} references a missing leaf")
                })?;
                if leaf.elements.is_empty() {
                    return Err(format!("AABB tree leaf {leaf_idx} is empty"));
                }
                leaves += 1;
                payloads_in_leaves += leaf.elements.len();
                for element in &leaf.elements {
                    let info = self.payload_to_info.get(&element.payload).ok_or_else(|| {
                        format!("AABB tree leaf {leaf_idx} holds an unknown payload")
                    })?;
                    if info.leaf_idx != leaf_idx {
                        return Err(format!(
                            "AABB tree leaf {leaf_idx} disagrees with payload record"
                        ));
                    }
                    if self.config.dynamic_tree
                        && !node.children_bounds[0].contains(&element.bounds)
                    {
                        return Err(format!(
                            "AABB tree leaf node {node_idx} does not contain an element"
                        ));
                    }
                }
            } else {
                for child_slot in 0..2 {
                    let child_idx = node.children_nodes[child_slot];
                    let child = self.nodes.get(child_idx).ok_or_else(|| {
                        format!("AABB tree node {node_idx} references a missing child")
                    })?;
                    if self.config.dynamic_tree && child.parent_node != node_idx {
                        return Err(format!("AABB tree child {child_idx} has an invalid parent"));
                    }
                    let child_bounds = self.node_bounds(child_idx);
                    if !node.children_bounds[child_slot].contains(&child_bounds) {
                        return Err(format!(
                            "AABB tree node {node_idx} does not contain child {child_idx}"
                        ));
                    }
                    stack.push((child_idx, node_idx, node_depth + 1));
                }
            }
        }
        if self.payload_to_info.len()
            != payloads_in_leaves + self.dirty_elements.len() + self.global_payloads.len()
        {
            return Err("AABB tree payload map does not match stored elements".into());
        }
        for (index, element) in self.dirty_elements.iter().enumerate() {
            let info = self
                .payload_to_info
                .get(&element.payload)
                .ok_or_else(|| format!("AABB tree dirty element {index} has no payload record"))?;
            if info.dirty_payload_idx != index {
                return Err("AABB tree dirty element record is inconsistent".into());
            }
        }
        for (index, element) in self.global_payloads.iter().enumerate() {
            let info = self
                .payload_to_info
                .get(&element.payload)
                .ok_or_else(|| format!("AABB tree global element {index} has no payload record"))?;
            if info.global_payload_idx != index {
                return Err("AABB tree global element record is inconsistent".into());
            }
        }
        Ok(FAABBTreeStats {
            nodes: seen.len(),
            leaves,
            payloads: self.payload_to_info.len(),
            dirty_elements: self.dirty_elements.len(),
            depth,
        })
    }
}

/// Recursively build one static node and its subtree, returning real element bounds.
fn build_static_node<TPayload>(
    config: &FAABBTreeConfig,
    elements: Vec<TPayloadBoundsElement<TPayload>>,
    node_idx: usize,
    depth: usize,
    nodes: &mut Vec<TAABBTreeNode>,
    leaves: &mut Vec<TAABBTreeLeafArray<TPayload>>,
    payload_to_info: &mut HashMap<TPayload, FAABBTreePayloadInfo>,
) -> FAABB3
where
    TPayload: Copy + Eq + Hash,
{
    let mut bounds = FAABB3::empty();
    for element in &elements {
        bounds.grow_to_include(&element.bounds);
    }
    if elements.len() <= config.max_children_in_leaf || depth >= config.max_tree_depth {
        let leaf_idx = leaves.len();
        leaves.push(TAABBTreeLeafArray::new(elements.clone()));
        let node = &mut nodes[node_idx];
        node.is_leaf = true;
        node.children_nodes[0] = leaf_idx;
        for element in &elements {
            let mut info = FAABBTreePayloadInfo::new();
            info.leaf_idx = leaf_idx;
            payload_to_info.insert(element.payload, info);
        }
        return bounds;
    }
    let mut average = [0.; 3];
    let mut variance = [0.; 3];
    for (index, element) in elements.iter().enumerate() {
        let center = element.bounds.center();
        let count = (index + 1) as f64;
        let delta: FVector = std::array::from_fn(|axis| center[axis] - average[axis]);
        for axis in 0..3 {
            average[axis] += delta[axis] / count;
        }
        for axis in 0..3 {
            let updated_delta = center[axis] - average[axis];
            variance[axis] += updated_delta * delta[axis];
        }
    }
    let axis = if variance[0] > variance[1] {
        if variance[0] > variance[2] { 0 } else { 2 }
    } else if variance[1] > variance[2] {
        1
    } else {
        2
    };
    let split_center = average[axis];
    let mut left = Vec::new();
    let mut right = Vec::new();
    for element in elements {
        if element.bounds.center()[axis] <= split_center {
            left.push(element);
        } else {
            right.push(element);
        }
    }
    if left.is_empty() || right.is_empty() {
        let mut all = left;
        all.extend(right);
        let mut all_bounds = FAABB3::empty();
        for element in &all {
            all_bounds.grow_to_include(&element.bounds);
        }
        let leaf_idx = leaves.len();
        leaves.push(TAABBTreeLeafArray::new(all.clone()));
        let node = &mut nodes[node_idx];
        node.is_leaf = true;
        node.children_nodes[0] = leaf_idx;
        for element in &all {
            let mut info = FAABBTreePayloadInfo::new();
            info.leaf_idx = leaf_idx;
            payload_to_info.insert(element.payload, info);
        }
        return all_bounds;
    }
    let mut left_bounds = FAABB3::empty();
    for element in &left {
        left_bounds.grow_to_include(&element.bounds);
    }
    let mut right_bounds = FAABB3::empty();
    for element in &right {
        right_bounds.grow_to_include(&element.bounds);
    }
    let left_idx = nodes.len();
    nodes.push(TAABBTreeNode::new());
    let right_idx = nodes.len();
    nodes.push(TAABBTreeNode::new());
    {
        let node = &mut nodes[node_idx];
        node.is_leaf = false;
        node.children_nodes[0] = left_idx;
        node.children_nodes[1] = right_idx;
        node.children_bounds[0] = left_bounds;
        node.children_bounds[1] = right_bounds;
    }
    let _ = build_static_node(
        config,
        left,
        left_idx,
        depth + 1,
        nodes,
        leaves,
        payload_to_info,
    );
    let _ = build_static_node(
        config,
        right,
        right_idx,
        depth + 1,
        nodes,
        leaves,
        payload_to_info,
    );
    left_bounds.union(&right_bounds)
}
