use ue_core::transform::FVector;

use super::bounding_volume::FAABB3;

/// Default depth limit used while splitting object bounds.
pub const DEFAULT_MAX_LEVELS: usize = 12;

/// One node of the top-down bounding volume hierarchy.
#[derive(Clone, Debug)]
pub struct FBVHNode {
    pub bounds: FAABB3,
    pub children: Vec<usize>,
    pub leaf: Option<usize>,
}

/// Top-down bounding volume hierarchy over externally supplied object bounds.
#[derive(Clone, Debug)]
pub struct TBoundingVolumeHierarchy {
    nodes: Vec<FBVHNode>,
    leaves: Vec<Vec<usize>>,
    object_bounds: Vec<FAABB3>,
    max_levels: usize,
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
            nodes: Vec::new(),
            leaves: Vec::new(),
            object_bounds: Vec::new(),
            max_levels: DEFAULT_MAX_LEVELS,
        }
    }

    /// Construct a hierarchy with an explicit depth limit.
    pub fn with_max_levels(max_levels: usize) -> Result<Self, String> {
        if max_levels == 0 {
            return Err("BVH depth limit must be positive".into());
        }
        let mut hierarchy = Self::new();
        hierarchy.max_levels = max_levels;
        Ok(hierarchy)
    }

    /// Build a hierarchy over a set of object bounds.
    pub fn build(bounds: &[FAABB3], max_levels: usize) -> Result<Self, String> {
        let mut hierarchy = Self::with_max_levels(max_levels)?;
        hierarchy.rebuild(bounds)?;
        Ok(hierarchy)
    }

    /// Replace every object bound and regenerate the hierarchy.
    pub fn update_hierarchy(&mut self, bounds: &[FAABB3]) -> Result<(), String> {
        self.rebuild(bounds)
    }

    /// Return the configured depth limit.
    pub fn max_levels(&self) -> usize {
        self.max_levels
    }

    /// Count the nodes currently stored in the hierarchy.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Count the leaves currently stored in the hierarchy.
    pub fn leaf_count(&self) -> usize {
        self.leaves.len()
    }

    /// Return the bounds of the root node.
    pub fn bounds(&self) -> Option<FAABB3> {
        self.nodes.first().map(|node| node.bounds)
    }

    /// Validate object bounds and rebuild every node and leaf.
    fn rebuild(&mut self, bounds: &[FAABB3]) -> Result<(), String> {
        for (index, item) in bounds.iter().enumerate() {
            if !item.is_valid() {
                return Err(format!(
                    "Invalid BVH object bounds at index {index}: {item:?}"
                ));
            }
        }
        self.nodes.clear();
        self.leaves.clear();
        self.object_bounds = bounds.to_vec();
        if bounds.is_empty() {
            return Ok(());
        }
        let mut indices: Vec<usize> = (0..bounds.len()).collect();
        self.build_node(&mut indices, 0).map(|_| ())
    }

    /// Recursively split an index slice along its widest object-center axis.
    fn build_node(&mut self, indices: &mut [usize], level: usize) -> Result<usize, String> {
        let mut node_bounds = FAABB3::empty();
        for &index in indices.iter() {
            let bounds = self
                .object_bounds
                .get(index)
                .ok_or_else(|| format!("BVH node references missing object {index}"))?;
            node_bounds.grow_to_include(bounds);
        }
        let node_index = self.nodes.len();
        self.nodes.push(FBVHNode {
            bounds: node_bounds,
            children: Vec::new(),
            leaf: None,
        });
        if indices.len() <= 1 || level >= self.max_levels {
            let leaf_index = self.leaves.len();
            self.leaves.push(indices.to_vec());
            self.nodes[node_index].leaf = Some(leaf_index);
            return Ok(node_index);
        }
        let axis = self.split_axis(indices);
        {
            let bounds = &self.object_bounds;
            indices.sort_unstable_by(|&left, &right| {
                let left_center = bounds[left].center()[axis];
                let right_center = bounds[right].center()[axis];
                left_center.total_cmp(&right_center).then(left.cmp(&right))
            });
        }
        let middle = indices.len() / 2;
        let (left, right) = indices.split_at_mut(middle);
        let left_index = self.build_node(left, level + 1)?;
        let right_index = self.build_node(right, level + 1)?;
        self.nodes[node_index].children = vec![left_index, right_index];
        Ok(node_index)
    }

    /// Select the axis with the widest spread of object centers.
    fn split_axis(&self, indices: &[usize]) -> usize {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for &index in indices {
            if let Some(bounds) = self.object_bounds.get(index) {
                let center = bounds.center();
                for axis in 0..3 {
                    low[axis] = low[axis].min(center[axis]);
                    high[axis] = high[axis].max(center[axis]);
                }
            }
        }
        let mut axis = 0;
        for candidate in 1..3 {
            if high[candidate] - low[candidate] > high[axis] - low[axis] {
                axis = candidate;
            }
        }
        axis
    }

    /// Collect object indices whose bounds overlap a query AABB.
    pub fn find_all_intersections_box(&self, query: &FAABB3) -> Vec<usize> {
        let mut results = Vec::new();
        if self.nodes.is_empty() || !query.is_valid() {
            return results;
        }
        let mut stack = vec![0];
        while let Some(index) = stack.pop() {
            let Some(node) = self.nodes.get(index) else {
                continue;
            };
            if !node.bounds.intersects(query) {
                continue;
            }
            if let Some(leaf) = node.leaf {
                if let Some(items) = self.leaves.get(leaf) {
                    for &item in items {
                        if self
                            .object_bounds
                            .get(item)
                            .is_some_and(|bounds| bounds.intersects(query))
                        {
                            results.push(item);
                        }
                    }
                }
            } else {
                stack.extend(node.children.iter().copied());
            }
        }
        results.sort_unstable();
        results
    }

    /// Collect object indices whose bounds contain a point.
    pub fn find_all_intersections_point(&self, point: FVector) -> Vec<usize> {
        self.find_all_intersections_box(&FAABB3::from_point(point))
    }

    /// Collect object indices whose bounds a finite normalized ray can reach.
    pub fn find_all_intersections_ray(
        &self,
        start: FVector,
        direction: FVector,
        length: f64,
    ) -> Vec<usize> {
        let mut results = Vec::new();
        if self.nodes.is_empty() || !length.is_finite() || length < 0. {
            return results;
        }
        if !start.iter().all(|value| value.is_finite()) {
            return results;
        }
        let Some(dir) = normalize_direction(direction) else {
            return results;
        };
        let mut stack = vec![0];
        while let Some(index) = stack.pop() {
            let Some(node) = self.nodes.get(index) else {
                continue;
            };
            if node.bounds.raycast_normalized(start, dir, length).is_none() {
                continue;
            }
            if let Some(leaf) = node.leaf {
                if let Some(items) = self.leaves.get(leaf) {
                    for &item in items {
                        if self.object_bounds.get(item).is_some_and(|bounds| {
                            bounds.raycast_normalized(start, dir, length).is_some()
                        }) {
                            results.push(item);
                        }
                    }
                }
            } else {
                stack.extend(node.children.iter().copied());
            }
        }
        results.sort_unstable();
        results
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

/// Normalize a direction vector when it has a finite positive length.
fn normalize_direction(direction: FVector) -> Option<FVector> {
    let magnitude = direction[0].hypot(direction[1]).hypot(direction[2]);
    if !magnitude.is_finite() || magnitude <= f64::EPSILON {
        return None;
    }
    Some(direction.map(|value| value / magnitude))
}
