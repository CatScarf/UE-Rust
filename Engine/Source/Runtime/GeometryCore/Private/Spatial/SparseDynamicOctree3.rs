use crate::math_util::FAxisAlignedBox3d;
use std::collections::{BTreeMap, BTreeSet};

/// Single sparse octree cell matching UE 6 FSparseOctreeCell.
#[derive(Debug, Clone, PartialEq)]
pub struct FSparseOctreeCell {
    pub cell_id: u32,
    pub level: u8,
    pub index: [i32; 3],
    pub children: [u32; 8],
    pub objects: Vec<i32>,
}

impl FSparseOctreeCell {
    pub const INVALID_ID: u32 = u32::MAX;
    pub const INVALID_LEVEL: u8 = u8::MAX;

    /// Construct a new empty octree cell at `(level, index)`.
    pub fn new(cell_id: u32, level: u8, index: [i32; 3]) -> Self {
        Self {
            cell_id,
            level,
            index,
            children: [Self::INVALID_ID; 8],
            objects: Vec::new(),
        }
    }

    /// Return true when child slot `child_idx` (`0..8`) is allocated.
    pub fn has_child(&self, child_idx: usize) -> bool {
        self.children[child_idx] != Self::INVALID_ID
    }
}

/// Dynamic sparse loose octree supporting incremental insert, remove, and range queries matching UE 6 FSparseDynamicOctree3.
#[derive(Debug, Clone)]
pub struct FSparseDynamicOctree3 {
    pub root_dimension: f64,
    pub max_tree_depth: u8,
    pub max_expand_factor: f64,
    pub cells: Vec<FSparseOctreeCell>,
    pub root_cells: BTreeMap<[i32; 3], u32>,
    pub object_to_cell: BTreeMap<i32, u32>,
    pub object_bounds: BTreeMap<i32, FAxisAlignedBox3d>,
    pub spill_objects: BTreeSet<i32>,
}

impl Default for FSparseDynamicOctree3 {
    /// Construct a sparse octree with default root dimension `10.0` and depth `10`.
    fn default() -> Self {
        Self {
            root_dimension: 10.0,
            max_tree_depth: 10,
            max_expand_factor: 0.25,
            cells: Vec::new(),
            root_cells: BTreeMap::new(),
            object_to_cell: BTreeMap::new(),
            object_bounds: BTreeMap::new(),
            spill_objects: BTreeSet::new(),
        }
    }
}

impl FSparseDynamicOctree3 {
    pub const SPILL_CELL_ID: u32 = u32::MAX - 1;

    /// Return true when `object_id` is currently stored in this octree.
    pub fn contains_object(&self, object_id: i32) -> bool {
        self.object_to_cell.contains_key(&object_id)
    }

    /// Compute the cell width at octree `level`.
    pub fn get_cell_width(&self, level: u8) -> f64 {
        self.root_dimension / f64::from(1u32 << level.min(20))
    }

    /// Compute the loose bounding box of a cell at `(level, index)`.
    pub fn get_cell_box(&self, level: u8, index: [i32; 3]) -> FAxisAlignedBox3d {
        let w = self.get_cell_width(level);
        let pad = w * self.max_expand_factor;
        let min = [
            f64::from(index[0]) * w - pad,
            f64::from(index[1]) * w - pad,
            f64::from(index[2]) * w - pad,
        ];
        let max = [
            f64::from(index[0] + 1) * w + pad,
            f64::from(index[1] + 1) * w + pad,
            f64::from(index[2] + 1) * w + pad,
        ];
        FAxisAlignedBox3d { min, max }
    }

    /// Insert `object_id` with axis-aligned `bounds` into the deepest fitting cell (or spill set).
    pub fn insert_object(&mut self, object_id: i32, bounds: FAxisAlignedBox3d) {
        if self.contains_object(object_id) {
            self.remove_object(object_id);
        }
        self.object_bounds.insert(object_id, bounds);
        let center = box_center(&bounds);
        let root_idx = [
            (center[0] / self.root_dimension).floor() as i32,
            (center[1] / self.root_dimension).floor() as i32,
            (center[2] / self.root_dimension).floor() as i32,
        ];
        if !box_contains(&self.get_cell_box(0, root_idx), &bounds) {
            self.spill_objects.insert(object_id);
            self.object_to_cell.insert(object_id, Self::SPILL_CELL_ID);
            return;
        }
        let mut cell_id = if let Some(&id) = self.root_cells.get(&root_idx) {
            id
        } else {
            let id = self.cells.len() as u32;
            self.cells.push(FSparseOctreeCell::new(id, 0, root_idx));
            self.root_cells.insert(root_idx, id);
            id
        };

        while self.cells[cell_id as usize].level < self.max_tree_depth {
            let level = self.cells[cell_id as usize].level;
            let idx = self.cells[cell_id as usize].index;
            let w = self.get_cell_width(level);
            let cell_mid = [
                (f64::from(idx[0]) + 0.5) * w,
                (f64::from(idx[1]) + 0.5) * w,
                (f64::from(idx[2]) + 0.5) * w,
            ];
            let child_slot = usize::from(center[0] >= cell_mid[0])
                | (usize::from(center[1] >= cell_mid[1]) << 1)
                | (usize::from(center[2] >= cell_mid[2]) << 2);
            let child_idx = [
                idx[0] * 2 + i32::from((child_slot & 1) != 0),
                idx[1] * 2 + i32::from((child_slot & 2) != 0),
                idx[2] * 2 + i32::from((child_slot & 4) != 0),
            ];
            if !box_contains(&self.get_cell_box(level + 1, child_idx), &bounds) {
                break;
            }
            let existing = self.cells[cell_id as usize].children[child_slot];
            if existing != FSparseOctreeCell::INVALID_ID {
                cell_id = existing;
            } else {
                let new_id = self.cells.len() as u32;
                self.cells
                    .push(FSparseOctreeCell::new(new_id, level + 1, child_idx));
                self.cells[cell_id as usize].children[child_slot] = new_id;
                cell_id = new_id;
                break;
            }
        }
        self.cells[cell_id as usize].objects.push(object_id);
        self.object_to_cell.insert(object_id, cell_id);
    }

    /// Remove `object_id` from whichever cell or spill set currently stores it.
    pub fn remove_object(&mut self, object_id: i32) -> bool {
        let Some(cell_id) = self.object_to_cell.remove(&object_id) else {
            return false;
        };
        self.object_bounds.remove(&object_id);
        if cell_id == Self::SPILL_CELL_ID {
            return self.spill_objects.remove(&object_id);
        }
        if let Some(cell) = self.cells.get_mut(cell_id as usize)
            && let Some(pos) = cell.objects.iter().position(|&id| id == object_id)
        {
            cell.objects.swap_remove(pos);
            return true;
        }
        false
    }

    /// Collect all object IDs whose loose cells intersect `query_bounds`.
    pub fn range_query(&self, query_bounds: &FAxisAlignedBox3d) -> Vec<i32> {
        let mut results = Vec::new();
        for &obj in &self.spill_objects {
            if self
                .object_bounds
                .get(&obj)
                .is_none_or(|b| boxes_overlap(b, query_bounds))
            {
                results.push(obj);
            }
        }
        let mut stack = Vec::new();
        for (&root_idx, &root_id) in &self.root_cells {
            if boxes_overlap(&self.get_cell_box(0, root_idx), query_bounds) {
                stack.push(root_id);
            }
        }
        while let Some(cid) = stack.pop() {
            let cell = &self.cells[cid as usize];
            for &obj in &cell.objects {
                if self
                    .object_bounds
                    .get(&obj)
                    .is_none_or(|b| boxes_overlap(b, query_bounds))
                {
                    results.push(obj);
                }
            }
            for &child_id in &cell.children {
                if child_id != FSparseOctreeCell::INVALID_ID {
                    let child = &self.cells[child_id as usize];
                    if boxes_overlap(&self.get_cell_box(child.level, child.index), query_bounds) {
                        stack.push(child_id);
                    }
                }
            }
        }
        results
    }
}

/// Return the geometric center of `box3`.
fn box_center(box3: &FAxisAlignedBox3d) -> [f64; 3] {
    [
        0.5 * (box3.min[0] + box3.max[0]),
        0.5 * (box3.min[1] + box3.max[1]),
        0.5 * (box3.min[2] + box3.max[2]),
    ]
}

/// Return true when `outer` completely encloses `inner`.
fn box_contains(outer: &FAxisAlignedBox3d, inner: &FAxisAlignedBox3d) -> bool {
    inner.min[0] >= outer.min[0]
        && inner.min[1] >= outer.min[1]
        && inner.min[2] >= outer.min[2]
        && inner.max[0] <= outer.max[0]
        && inner.max[1] <= outer.max[1]
        && inner.max[2] <= outer.max[2]
}

/// Return true when two axis-aligned boxes overlap.
fn boxes_overlap(a: &FAxisAlignedBox3d, b: &FAxisAlignedBox3d) -> bool {
    a.min[0] <= b.max[0]
        && a.max[0] >= b.min[0]
        && a.min[1] <= b.max[1]
        && a.max[1] >= b.min[1]
        && a.min[2] <= b.max[2]
        && a.max[2] >= b.min[2]
}
