use ue_core::transform::FVector;

use super::bounding_volume::FAABB3;

/// Sentinel for an absent split axis or leaf index in upstream i32 form.
const INDEX_NONE_I32: i32 = -1;
/// Default depth limit used by Chaos bounding volume hierarchies.
pub const DEFAULT_MAX_LEVELS: usize = 12;
/// Upstream MIN_NUM_OBJECTS threshold for splitting a node.
const MIN_NUM_OBJECTS: usize = 5;
/// Maximum children stored by one octree node.
const MAX_CHILDREN: usize = 8;

/// One node of the upstream bounding volume hierarchy storage.
#[derive(Clone, Debug)]
pub struct FBVHNode {
    pub min: FVector,
    pub max: FVector,
    pub axis: i32,
    pub children: [usize; MAX_CHILDREN],
    pub child_count: usize,
    pub leaf_index: i32,
}

impl FBVHNode {
    /// Construct an empty node with no children and no leaf.
    fn new() -> Self {
        Self {
            min: [0.; 3],
            max: [0.; 3],
            axis: INDEX_NONE_I32,
            children: [0; MAX_CHILDREN],
            child_count: 0,
            leaf_index: INDEX_NONE_I32,
        }
    }

    /// Return the node region bounds in AABB form.
    fn bounds(&self) -> FAABB3 {
        FAABB3::new(self.min, self.max)
    }
}

/// Counts of object bounds below or above the next-level split planes.
#[derive(Clone, Copy, Default)]
struct FSplitCount {
    neg: [i32; 3],
    pos: [i32; 3],
}

/// Accumulate next-level split counts for one object bounding box.
fn accumulate_next_level_count(bounds: &FAABB3, midpoint: FVector, counts: &mut FSplitCount) {
    for axis in 0..3 {
        if bounds.max[axis] < midpoint[axis] || bounds.min[axis] < midpoint[axis] {
            counts.neg[axis] += 1;
        }
        if bounds.min[axis] > midpoint[axis] || bounds.max[axis] > midpoint[axis] {
            counts.pos[axis] += 1;
        }
    }
}

/// Compute the union of a set of object bounds.
fn union_bounds(bounds: &[FAABB3], objects: &[usize]) -> FAABB3 {
    let mut result = FAABB3::empty();
    for &index in objects {
        if let Some(item) = bounds.get(index) {
            result.grow_to_include(item);
        }
    }
    result
}

/// Choose the global split axis and box from object bounds.
fn compute_global_box_and_split_axis(
    bounds: &[FAABB3],
    objects: &[usize],
    allow_multiple_splitting: bool,
) -> (FAABB3, i32) {
    let global_box = union_bounds(bounds, objects);
    let extents = global_box.extents();
    let mut axis = 0;
    if extents[2] > extents[0] && extents[2] > extents[1] {
        axis = 2;
    } else if extents[1] > extents[0] {
        axis = 1;
    }
    let mut signed_axis = axis as i32;
    if allow_multiple_splitting
        && extents[axis] < extents[(axis + 1) % 3] * 1.25
        && extents[axis] < extents[(axis + 2) % 3] * 1.25
        && objects.len() > 4 * MIN_NUM_OBJECTS
    {
        signed_axis = INDEX_NONE_I32;
    }
    (global_box, signed_axis)
}

/// Remap child node and leaf indices after merging a local subtree.
fn remap_subtree(nodes: &mut [FBVHNode], element_offset: usize, leaf_offset: usize) {
    for node in nodes {
        if node.child_count > 0 {
            for index in 0..node.child_count {
                node.children[index] += element_offset;
            }
        } else if node.leaf_index >= 0 {
            node.leaf_index += leaf_offset as i32;
        }
    }
}

/// Append a completed child subtree and return the global root node index.
fn merge_child_subtree(
    child_elements: &mut [FBVHNode],
    child_leafs: &mut [Vec<usize>],
    out_elements: &mut Vec<FBVHNode>,
    out_leafs: &mut Vec<Vec<usize>>,
) -> usize {
    let element_offset = out_elements.len();
    let leaf_offset = out_leafs.len();
    remap_subtree(child_elements, element_offset, leaf_offset);
    let root = element_offset;
    out_elements.extend(child_elements.iter().cloned());
    out_leafs.extend(child_leafs.iter().cloned());
    root
}

/// Recursive level generator state shared by the two-way and eight-way builds.
struct FBVHBuildContext<'a> {
    bounds: &'a [FAABB3],
    max_levels: usize,
    elements: &'a mut Vec<FBVHNode>,
    leafs: &'a mut Vec<Vec<usize>>,
}

impl FBVHBuildContext<'_> {
    /// Recursively generate the two-way split at the world center.
    fn generate_two_way(
        &mut self,
        global_box: FAABB3,
        objects: &[usize],
        axis: usize,
        level: usize,
        allow_multiple_splitting: bool,
    ) -> usize {
        let world_center = global_box.center();
        let mut next_bounds = [FAABB3::empty(); 2];
        let mut next_centers = [[0.; 3]; 2];
        for side in 0..2 {
            let mut min_side = global_box.min;
            let mut max_side = global_box.max;
            if side == 0 {
                max_side[axis] = world_center[axis];
            } else {
                min_side[axis] = world_center[axis];
            }
            next_bounds[side] = FAABB3::new(min_side, max_side);
            next_centers[side] = next_bounds[side].center();
        }
        let mut local_objects: [Vec<usize>; 2] = std::array::from_fn(|_| Vec::new());
        let mut next_counts = [FSplitCount::default(); 2];
        for &object in objects {
            let Some(object_box) = self.bounds.get(object) else {
                continue;
            };
            let min_side = object_box.min[axis] < world_center[axis];
            let max_side = object_box.max[axis] >= world_center[axis];
            if min_side {
                local_objects[0].push(object);
                accumulate_next_level_count(object_box, next_centers[0], &mut next_counts[0]);
            }
            if max_side {
                local_objects[1].push(object);
                accumulate_next_level_count(object_box, next_centers[1], &mut next_counts[1]);
            }
        }
        let mut local_nodes = [FBVHNode::new(), FBVHNode::new()];
        for side in 0..2 {
            local_nodes[side].min = next_bounds[side].min;
            local_nodes[side].max = next_bounds[side].max;
            local_nodes[side].axis = INDEX_NONE_I32;
            local_nodes[side].leaf_index = INDEX_NONE_I32;
            let can_split = local_objects[side].len() > MIN_NUM_OBJECTS
                && level < self.max_levels
                && local_objects[side].len() < objects.len();
            if can_split {
                let mut best_axis = 0;
                let mut max_culled = 0;
                for candidate in 0..3 {
                    let culled =
                        next_counts[side].neg[candidate].min(next_counts[side].pos[candidate]);
                    if culled > max_culled {
                        max_culled = culled;
                        best_axis = candidate;
                    }
                }
                local_nodes[side].axis = best_axis as i32;
                let mut child_elements = Vec::new();
                let mut child_leafs = Vec::new();
                let child_start = {
                    let mut context = FBVHBuildContext {
                        bounds: self.bounds,
                        max_levels: self.max_levels,
                        elements: &mut child_elements,
                        leafs: &mut child_leafs,
                    };
                    context.generate(
                        next_bounds[side],
                        &local_objects[side],
                        best_axis as i32,
                        level + 1,
                        allow_multiple_splitting,
                    )
                };
                let offset = merge_child_subtree(
                    &mut child_elements,
                    &mut child_leafs,
                    self.elements,
                    self.leafs,
                );
                let root = offset + child_start;
                let count = 2;
                for (child, slot) in local_nodes[side]
                    .children
                    .iter_mut()
                    .enumerate()
                    .take(count)
                {
                    *slot = root + child;
                }
                local_nodes[side].child_count = count;
            } else {
                local_nodes[side].leaf_index = self.leafs.len() as i32;
                self.leafs.push(local_objects[side].clone());
            }
        }
        let min_element = self.elements.len();
        self.elements.push(local_nodes[0].clone());
        self.elements.push(local_nodes[1].clone());
        min_element
    }

    /// Recursively generate the eight-way octree split at the world center.
    fn generate_eight_way(&mut self, global_box: FAABB3, objects: &[usize], level: usize) -> usize {
        let world_center = global_box.center();
        let mut local_objects: [Vec<usize>; 8] = std::array::from_fn(|_| Vec::new());
        for &object in objects {
            let Some(object_box) = self.bounds.get(object) else {
                continue;
            };
            let min_x = object_box.min[0] < world_center[0];
            let max_x = object_box.max[0] >= world_center[0];
            let min_y = object_box.min[1] < world_center[1];
            let max_y = object_box.max[1] >= world_center[1];
            let min_z = object_box.min[2] < world_center[2];
            let max_z = object_box.max[2] >= world_center[2];
            for (group, local) in local_objects.iter_mut().enumerate() {
                let x_ok = if group & 1 == 0 { min_x } else { max_x };
                let y_ok = if group & 2 == 0 { min_y } else { max_y };
                let z_ok = if group & 4 == 0 { min_z } else { max_z };
                if x_ok && y_ok && z_ok {
                    local.push(object);
                }
            }
        }
        let mut local_nodes: [FBVHNode; 8] = std::array::from_fn(|_| FBVHNode::new());
        for group in 0..8 {
            let mut min_side = global_box.min;
            let mut max_side = global_box.max;
            if group & 1 == 0 {
                max_side[0] = world_center[0];
            } else {
                min_side[0] = world_center[0];
            }
            if group & 2 == 0 {
                max_side[1] = world_center[1];
            } else {
                min_side[1] = world_center[1];
            }
            if group & 4 == 0 {
                max_side[2] = world_center[2];
            } else {
                min_side[2] = world_center[2];
            }
            local_nodes[group].min = min_side;
            local_nodes[group].max = max_side;
            local_nodes[group].axis = INDEX_NONE_I32;
            local_nodes[group].leaf_index = INDEX_NONE_I32;
            let can_split = local_objects[group].len() > MIN_NUM_OBJECTS
                && level < self.max_levels
                && local_objects[group].len() < objects.len();
            if can_split {
                let local_box = FAABB3::new(min_side, max_side);
                let extents = local_box.extents();
                let mut next_axis = 0;
                if extents[2] > extents[0] && extents[2] > extents[1] {
                    next_axis = 2;
                } else if extents[1] > extents[0] {
                    next_axis = 1;
                }
                let mut signed_axis = next_axis as i32;
                if extents[next_axis] < extents[(next_axis + 1) % 3] * 1.25
                    && extents[next_axis] < extents[(next_axis + 2) % 3] * 1.25
                    && local_objects[group].len() > 4 * MIN_NUM_OBJECTS
                {
                    signed_axis = INDEX_NONE_I32;
                }
                local_nodes[group].axis = signed_axis;
                let mut child_elements = Vec::new();
                let mut child_leafs = Vec::new();
                let child_start = {
                    let mut context = FBVHBuildContext {
                        bounds: self.bounds,
                        max_levels: self.max_levels,
                        elements: &mut child_elements,
                        leafs: &mut child_leafs,
                    };
                    context.generate(
                        local_box,
                        &local_objects[group],
                        signed_axis,
                        level + 1,
                        true,
                    )
                };
                let offset = merge_child_subtree(
                    &mut child_elements,
                    &mut child_leafs,
                    self.elements,
                    self.leafs,
                );
                let root = offset + child_start;
                let count = if signed_axis == INDEX_NONE_I32 { 8 } else { 2 };
                for (child, slot) in local_nodes[group]
                    .children
                    .iter_mut()
                    .enumerate()
                    .take(count)
                {
                    *slot = root + child;
                }
                local_nodes[group].child_count = count;
            } else {
                local_nodes[group].leaf_index = self.leafs.len() as i32;
                self.leafs.push(local_objects[group].clone());
            }
        }
        let min_element = self.elements.len();
        for node in &local_nodes {
            self.elements.push(node.clone());
        }
        min_element
    }

    /// Dispatch to the two-way or eight-way level generator.
    fn generate(
        &mut self,
        global_box: FAABB3,
        objects: &[usize],
        axis: i32,
        level: usize,
        allow_multiple_splitting: bool,
    ) -> usize {
        if axis == INDEX_NONE_I32 {
            self.generate_eight_way(global_box, objects, level)
        } else {
            self.generate_two_way(
                global_box,
                objects,
                axis as usize,
                level,
                allow_multiple_splitting,
            )
        }
    }
}
/// Flat-array bounding volume hierarchy matching Chaos TBoundingVolumeHierarchy.
#[derive(Clone, Debug)]
pub struct TBoundingVolumeHierarchy {
    object_bounds: Vec<FAABB3>,
    global_objects: Vec<usize>,
    scratch_all_objects: Vec<usize>,
    max_levels: usize,
    allow_multiple_splitting: bool,
    elements: Vec<FBVHNode>,
    leafs: Vec<Vec<usize>>,
}

impl Default for TBoundingVolumeHierarchy {
    /// Construct an empty hierarchy with the default depth limit.
    fn default() -> Self {
        Self::new()
    }
}

impl TBoundingVolumeHierarchy {
    /// Construct an empty hierarchy with the default depth limit.
    pub fn new() -> Self {
        Self {
            object_bounds: Vec::new(),
            global_objects: Vec::new(),
            scratch_all_objects: Vec::new(),
            max_levels: DEFAULT_MAX_LEVELS,
            allow_multiple_splitting: false,
            elements: Vec::new(),
            leafs: Vec::new(),
        }
    }

    /// Construct an empty hierarchy with an explicit depth limit.
    pub fn with_max_levels(max_levels: usize) -> Self {
        let mut hierarchy = Self::new();
        hierarchy.max_levels = max_levels;
        hierarchy
    }

    /// Build a hierarchy over a set of object bounds.
    pub fn build(bounds: &[FAABB3], max_levels: usize) -> Result<Self, String> {
        let mut hierarchy = Self::with_max_levels(max_levels);
        hierarchy.update_hierarchy(bounds)?;
        Ok(hierarchy)
    }

    /// Replace the stored object bounds and regenerate the hierarchy.
    pub fn update_hierarchy(&mut self, bounds: &[FAABB3]) -> Result<(), String> {
        self.object_bounds = bounds.to_vec();
        self.update_hierarchy_imp();
        Ok(())
    }

    /// Enable or disable the multiple-splitting octree path.
    pub fn set_allow_multiple_splitting(&mut self, allow: bool) {
        self.allow_multiple_splitting = allow;
    }

    /// Return the configured depth limit.
    pub fn max_levels(&self) -> usize {
        self.max_levels
    }

    /// Count the nodes currently stored in the hierarchy.
    pub fn node_count(&self) -> usize {
        self.elements.len()
    }

    /// Count the leaves currently stored in the hierarchy.
    pub fn leaf_count(&self) -> usize {
        self.leafs.len()
    }

    /// Borrow the object indices that were excluded from bounding boxes.
    pub fn global_objects(&self) -> &[usize] {
        &self.global_objects
    }

    /// Borrow the flat node array.
    pub fn elements(&self) -> &[FBVHNode] {
        &self.elements
    }

    /// Borrow the flat leaf array.
    pub fn leafs(&self) -> &[Vec<usize>] {
        &self.leafs
    }

    /// Return the bounds of the root node.
    pub fn bounds(&self) -> Option<FAABB3> {
        self.elements.first().map(|node| node.bounds())
    }

    /// Regenerate the node and leaf arrays from stored object bounds.
    fn update_hierarchy_imp(&mut self) {
        self.elements.clear();
        self.leafs.clear();
        self.global_objects.clear();
        self.scratch_all_objects.clear();
        for (index, bounds) in self.object_bounds.iter().enumerate() {
            if bounds.is_valid() {
                self.scratch_all_objects.push(index);
            } else {
                self.global_objects.push(index);
            }
        }
        if self.scratch_all_objects.is_empty() {
            return;
        }
        let (global_box, axis) = compute_global_box_and_split_axis(
            &self.object_bounds,
            &self.scratch_all_objects,
            self.allow_multiple_splitting,
        );
        let mut root = FBVHNode::new();
        root.min = global_box.min;
        root.max = global_box.max;
        root.axis = axis;
        root.leaf_index = INDEX_NONE_I32;
        self.elements.push(root);
        if self.scratch_all_objects.len() > MIN_NUM_OBJECTS {
            let objects = &self.scratch_all_objects;
            let start = {
                let mut context = FBVHBuildContext {
                    bounds: &self.object_bounds,
                    max_levels: self.max_levels,
                    elements: &mut self.elements,
                    leafs: &mut self.leafs,
                };
                context.generate(global_box, objects, axis, 1, self.allow_multiple_splitting)
            };
            let count = if axis == INDEX_NONE_I32 { 8 } else { 2 };
            let root = &mut self.elements[0];
            for (child, slot) in root.children.iter_mut().enumerate().take(count) {
                *slot = start + child;
            }
            root.child_count = count;
        } else {
            self.elements[0].leaf_index = self.leafs.len() as i32;
            self.leafs.push(self.scratch_all_objects.clone());
        }
    }

    /// Collect leaf candidates that overlap a query box.
    fn collect_box(&self, node_index: usize, query: &FAABB3, results: &mut Vec<usize>) {
        let Some(node) = self.elements.get(node_index) else {
            return;
        };
        if !node.bounds().intersects(query) {
            return;
        }
        if node.child_count == 0 {
            let Ok(leaf_index) = usize::try_from(node.leaf_index) else {
                return;
            };
            if let Some(leaf) = self.leafs.get(leaf_index) {
                for &object in leaf {
                    if self
                        .object_bounds
                        .get(object)
                        .is_some_and(|bounds| bounds.intersects(query))
                    {
                        results.push(object);
                    }
                }
            }
            return;
        }
        for &child in node.children.iter().take(node.child_count) {
            self.collect_box(child, query, results);
        }
    }

    /// Collect leaf candidates that contain or touch a point.
    fn collect_point(&self, node_index: usize, point: FVector, results: &mut Vec<usize>) {
        let Some(node) = self.elements.get(node_index) else {
            return;
        };
        let node_bounds = node.bounds();
        if node_bounds.signed_distance(point) > 0. {
            return;
        }
        if node.child_count == 0 {
            let Ok(leaf_index) = usize::try_from(node.leaf_index) else {
                return;
            };
            if let Some(leaf) = self.leafs.get(leaf_index) {
                for &object in leaf {
                    if self
                        .object_bounds
                        .get(object)
                        .is_some_and(|bounds| bounds.contains_point(point))
                    {
                        results.push(object);
                    }
                }
            }
            return;
        }
        let center = node_bounds.center();
        let child = if node.axis >= 0 {
            let axis = node.axis as usize;
            usize::from(point[axis] > center[axis])
        } else {
            let mut index = 0;
            if point[0] > center[0] {
                index += 1;
            }
            if point[1] > center[1] {
                index += 2;
            }
            if point[2] > center[2] {
                index += 4;
            }
            index
        };
        if child < node.child_count {
            self.collect_point(node.children[child], point, results);
        }
    }

    /// Collect leaf candidates reached by a ray.
    fn collect_ray(
        &self,
        node_index: usize,
        start: FVector,
        direction: FVector,
        length: f64,
        results: &mut Vec<usize>,
    ) {
        let Some(node) = self.elements.get(node_index) else {
            return;
        };
        if node
            .bounds()
            .raycast_normalized(start, direction, length)
            .is_none()
        {
            return;
        }
        if node.child_count == 0 {
            let Ok(leaf_index) = usize::try_from(node.leaf_index) else {
                return;
            };
            if let Some(leaf) = self.leafs.get(leaf_index) {
                for &object in leaf {
                    if self.object_bounds.get(object).is_some_and(|bounds| {
                        bounds
                            .raycast_normalized(start, direction, length)
                            .is_some()
                    }) {
                        results.push(object);
                    }
                }
            }
            return;
        }
        for &child in node.children.iter().take(node.child_count) {
            self.collect_ray(child, start, direction, length, results);
        }
    }

    /// Sort and deduplicate object indices, then append global objects.
    fn finish_objects(&self, results: &mut Vec<usize>) -> Vec<usize> {
        results.sort_unstable();
        results.dedup();
        results.extend_from_slice(&self.global_objects);
        results.sort_unstable();
        results.dedup();
        std::mem::take(results)
    }

    /// Collect object indices whose bounds overlap a query AABB.
    pub fn find_all_intersections_box(&self, query: &FAABB3) -> Vec<usize> {
        let mut results = Vec::new();
        if !query.is_valid() {
            return results;
        }
        if !self.elements.is_empty() {
            self.collect_box(0, query, &mut results);
        }
        self.finish_objects(&mut results)
    }

    /// Collect object indices whose bounds contain a point.
    pub fn find_all_intersections_point(&self, point: FVector) -> Vec<usize> {
        let mut results = Vec::new();
        if !self.elements.is_empty() {
            self.collect_point(0, point, &mut results);
        }
        self.finish_objects(&mut results)
    }

    /// Collect object indices whose bounds a finite ray can reach.
    pub fn find_all_intersections_ray(
        &self,
        start: FVector,
        direction: FVector,
        length: f64,
    ) -> Vec<usize> {
        let mut results = Vec::new();
        if length.is_finite() && length >= 0. && start.iter().all(|value| value.is_finite()) {
            let magnitude = direction[0].hypot(direction[1]).hypot(direction[2]);
            if magnitude.is_finite() && magnitude > f64::EPSILON && !self.elements.is_empty() {
                let dir = direction.map(|value| value / magnitude);
                self.collect_ray(0, start, dir, length, &mut results);
            }
        }
        self.finish_objects(&mut results)
    }

    /// Invoke a visitor for every object index overlapping a query AABB.
    pub fn visit_all_intersections(&self, query: &FAABB3, mut visitor: impl FnMut(usize)) -> usize {
        let results = self.find_all_intersections_box(query);
        for &item in &results {
            visitor(item);
        }
        results.len()
    }
}
