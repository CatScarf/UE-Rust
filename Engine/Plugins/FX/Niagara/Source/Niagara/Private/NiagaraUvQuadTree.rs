/// Area ratio threshold above which overlapping triangles stay in the parent node.
pub const NIAGARA_UV_QUADTREE_DUPLICATE_THRESHOLD: f64 = 0.25;

/// Quadrant indices matching `FNiagaraUvQuadTree::FSubTree` enum order.
pub const QUAD_TOP_LEFT: usize = 0;
/// Top-right quadrant index.
pub const QUAD_TOP_RIGHT: usize = 1;
/// Bottom-left quadrant index.
pub const QUAD_BOTTOM_LEFT: usize = 2;
/// Bottom-right quadrant index.
pub const QUAD_BOTTOM_RIGHT: usize = 3;

/// Axis-aligned 2D bounding box in UV space matching UE `FBox2D`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraUvBox2D {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

impl FNiagaraUvBox2D {
    /// Construct a 2D box from minimum and maximum UV corners.
    pub fn new(min: [f64; 2], max: [f64; 2]) -> Self {
        Self { min, max }
    }

    /// Return the geometric center of the box matching `FBox2D::GetCenter`.
    pub fn get_center(self) -> [f64; 2] {
        [
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
        ]
    }

    /// Return the half-extents of the box matching `FBox2D::GetExtent`.
    pub fn get_extent(self) -> [f64; 2] {
        [
            0.5 * (self.max[0] - self.min[0]),
            0.5 * (self.max[1] - self.min[1]),
        ]
    }

    /// Return the area of the 2D box matching `FBox2D::GetArea`.
    pub fn get_area(self) -> f64 {
        (self.max[0] - self.min[0]).max(0.0) * (self.max[1] - self.min[1]).max(0.0)
    }
}

/// Stored triangle node inside `FNiagaraUvQuadTree::ChildNodes`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraUvQuadTreeNode {
    pub coverage: FNiagaraUvBox2D,
    pub element_index: i32,
}

/// Internal or leaf quadtree cell matching `FNiagaraUvQuadTree::FSubTree`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraUvSubTree {
    pub coverage: FNiagaraUvBox2D,
    pub is_internal: bool,
    pub sub_tree_indices: [i32; 4],
    pub content_indices: Vec<usize>,
}

impl FNiagaraUvSubTree {
    /// Create a new leaf subtree spanning `coverage`.
    pub fn new(coverage: FNiagaraUvBox2D) -> Self {
        Self {
            coverage,
            is_internal: false,
            sub_tree_indices: [-1; 4],
            content_indices: Vec::new(),
        }
    }

    /// Return up to 4 child subtree indices overlapped by `uv_box` matching `FSubTree::GetQuads`.
    pub fn get_quads(&self, uv_box: FNiagaraUvBox2D) -> ([i32; 4], usize) {
        let mut quads = [-1; 4];
        let mut count = 0usize;
        if self.is_internal {
            let pos = self.coverage.get_center();
            let neg_x = uv_box.min[0] <= pos[0];
            let neg_y = uv_box.min[1] <= pos[1];
            let pos_x = uv_box.max[0] >= pos[0];
            let pos_y = uv_box.max[1] >= pos[1];

            if neg_x && neg_y {
                quads[count] = self.sub_tree_indices[QUAD_BOTTOM_LEFT];
                count += 1;
            }
            if pos_x && neg_y {
                quads[count] = self.sub_tree_indices[QUAD_BOTTOM_RIGHT];
                count += 1;
            }
            if neg_x && pos_y {
                quads[count] = self.sub_tree_indices[QUAD_TOP_LEFT];
                count += 1;
            }
            if pos_x && pos_y {
                quads[count] = self.sub_tree_indices[QUAD_TOP_RIGHT];
                count += 1;
            }
        }
        (quads, count)
    }
}

/// Spatial UV quadtree for triangle lookup matching UE `FNiagaraUvQuadTree`.
#[derive(Clone, Debug)]
pub struct FNiagaraUvQuadTree {
    pub node_capacity: usize,
    pub max_depth: usize,
    pub child_trees: Vec<FNiagaraUvSubTree>,
    pub child_nodes: Vec<FNiagaraUvQuadTreeNode>,
}

impl FNiagaraUvQuadTree {
    /// Create a quadtree spanning `[0, 1] x [0, 1]` matching `FNiagaraUvQuadTree::FNiagaraUvQuadTree`.
    pub fn new(node_capacity: usize, max_depth: usize) -> Self {
        let mut tree = Self {
            node_capacity,
            max_depth,
            child_trees: Vec::new(),
            child_nodes: Vec::new(),
        };
        tree.add_default_sub_tree();
        tree
    }

    /// Insert a triangle index with its UV bounding box matching `Insert`.
    pub fn insert(&mut self, triangle_index: i32, uv_box: FNiagaraUvBox2D) {
        let node_idx = self.child_nodes.len();
        self.child_nodes.push(FNiagaraUvQuadTreeNode {
            coverage: uv_box,
            element_index: triangle_index,
        });
        self.insert_element(0, node_idx, 0);
    }

    /// Reset quadtree to an empty root cell matching `Empty`.
    pub fn empty(&mut self) {
        self.child_trees.clear();
        self.child_nodes.clear();
        self.add_default_sub_tree();
    }

    /// Serialize quadtree into a flat `i32` buffer matching `FNiagaraUvQuadTree::Freeze`.
    pub fn freeze(&self) -> Vec<i32> {
        let mut out = Vec::new();
        if !self.child_trees.is_empty() {
            self.freeze_subtree(0, &mut out);
        }
        out
    }

    /// Query candidate triangle indices overlapping a UV point using the frozen buffer layout.
    pub fn query_frozen_point(frozen: &[i32], uv: [f64; 2]) -> Vec<i32> {
        let mut results = Vec::new();
        if frozen.len() < 5 {
            return results;
        }
        let mut node_offset = 0usize;
        let mut min_uv = [0.0f64, 0.0f64];
        let mut max_uv = [1.0f64, 1.0f64];
        loop {
            if node_offset + 5 > frozen.len() {
                break;
            }
            let tri_count = frozen[node_offset + 4].max(0) as usize;
            let tri_start = node_offset + 5;
            let tri_end = (tri_start + tri_count).min(frozen.len());
            results.extend_from_slice(&frozen[tri_start..tri_end]);

            let child_tl = frozen[node_offset + QUAD_TOP_LEFT];
            if child_tl < 0 {
                break;
            }
            let cx = 0.5 * (min_uv[0] + max_uv[0]);
            let cy = 0.5 * (min_uv[1] + max_uv[1]);
            let quad = match (uv[0] >= cx, uv[1] >= cy) {
                (false, true) => {
                    max_uv[0] = cx;
                    min_uv[1] = cy;
                    QUAD_TOP_LEFT
                }
                (true, true) => {
                    min_uv[0] = cx;
                    min_uv[1] = cy;
                    QUAD_TOP_RIGHT
                }
                (false, false) => {
                    max_uv[0] = cx;
                    max_uv[1] = cy;
                    QUAD_BOTTOM_LEFT
                }
                (true, false) => {
                    min_uv[0] = cx;
                    max_uv[1] = cy;
                    QUAD_BOTTOM_RIGHT
                }
            };
            let next_offset = frozen[node_offset + quad];
            if next_offset < 0 {
                break;
            }
            node_offset = next_offset as usize;
        }
        results
    }

    /// Add default `[0,1]x[0,1]` root subtree matching `AddDefaultSubTree`.
    fn add_default_sub_tree(&mut self) {
        self.child_trees
            .push(FNiagaraUvSubTree::new(FNiagaraUvBox2D::new(
                [0.0, 0.0],
                [1.0, 1.0],
            )));
    }

    /// Recursively freeze a subtree into `out` and return its start index (`FSubTree::Freeze`).
    fn freeze_subtree(&self, sub_tree_idx: usize, out: &mut Vec<i32>) -> i32 {
        let start_idx = out.len();
        out.extend_from_slice(&[-1, -1, -1, -1]);

        let tree = &self.child_trees[sub_tree_idx];
        out.push(tree.content_indices.len() as i32);
        for &content_idx in &tree.content_indices {
            out.push(self.child_nodes[content_idx].element_index);
        }

        if tree.is_internal {
            let mut child_offsets = [-1i32; 4];
            for (slot, &child_idx) in tree.sub_tree_indices.iter().enumerate() {
                child_offsets[slot] = self.freeze_subtree(child_idx as usize, out);
            }
            out[start_idx..start_idx + 4].copy_from_slice(&child_offsets);
        }
        start_idx as i32
    }

    /// Split a leaf cell into 4 quadrants and redistribute content matching `Split`.
    fn split(&mut self, sub_tree_idx: usize) {
        let parent_coverage = self.child_trees[sub_tree_idx].coverage;
        let extent = parent_coverage.get_extent();
        let c = parent_coverage.get_center();
        let tm = [c[0], c[1] + extent[1]];
        let ml = [c[0] - extent[0], c[1]];
        let mr = [c[0] + extent[0], c[1]];
        let bm = [c[0], c[1] - extent[1]];
        let bl = parent_coverage.min;
        let tr = parent_coverage.max;

        let tl_idx = self.child_trees.len() as i32;
        self.child_trees
            .push(FNiagaraUvSubTree::new(FNiagaraUvBox2D::new(ml, tm)));
        let tr_idx = self.child_trees.len() as i32;
        self.child_trees
            .push(FNiagaraUvSubTree::new(FNiagaraUvBox2D::new(c, tr)));
        let bl_idx = self.child_trees.len() as i32;
        self.child_trees
            .push(FNiagaraUvSubTree::new(FNiagaraUvBox2D::new(bl, c)));
        let br_idx = self.child_trees.len() as i32;
        self.child_trees
            .push(FNiagaraUvSubTree::new(FNiagaraUvBox2D::new(bm, mr)));

        let old_contents = std::mem::take(&mut self.child_trees[sub_tree_idx].content_indices);
        {
            let parent = &mut self.child_trees[sub_tree_idx];
            parent.sub_tree_indices[QUAD_TOP_LEFT] = tl_idx;
            parent.sub_tree_indices[QUAD_TOP_RIGHT] = tr_idx;
            parent.sub_tree_indices[QUAD_BOTTOM_LEFT] = bl_idx;
            parent.sub_tree_indices[QUAD_BOTTOM_RIGHT] = br_idx;
            parent.is_internal = true;
        }

        let mut large_contents = Vec::new();
        let parent_area = parent_coverage.get_area();
        for content_idx in old_contents {
            let content_cov = self.child_nodes[content_idx].coverage;
            let (quads, quad_count) = self.child_trees[sub_tree_idx].get_quads(content_cov);
            if quad_count == 1 {
                self.child_trees[quads[0] as usize]
                    .content_indices
                    .push(content_idx);
            } else {
                let overlap_min = [
                    content_cov.min[0].max(parent_coverage.min[0]),
                    content_cov.min[1].max(parent_coverage.min[1]),
                ];
                let overlap_max = [
                    content_cov.max[0].min(parent_coverage.max[0]),
                    content_cov.max[1].min(parent_coverage.max[1]),
                ];
                let overlap_box = FNiagaraUvBox2D::new(
                    overlap_min,
                    [
                        overlap_min[0].max(overlap_max[0]),
                        overlap_min[1].max(overlap_max[1]),
                    ],
                );
                let area_ratio = if parent_area > 0.0 {
                    overlap_box.get_area() / parent_area
                } else {
                    1.0
                };
                if area_ratio > NIAGARA_UV_QUADTREE_DUPLICATE_THRESHOLD {
                    large_contents.push(content_idx);
                } else {
                    for &quad_idx in quads.iter().take(quad_count) {
                        self.child_trees[quad_idx as usize]
                            .content_indices
                            .push(content_idx);
                    }
                }
            }
        }
        self.child_trees[sub_tree_idx].content_indices = large_contents;
    }

    /// Insert one node index into a subtree recursively matching `InsertElement`.
    fn insert_element(&mut self, sub_tree_idx: usize, content_idx: usize, current_depth: usize) {
        let uv_box = self.child_nodes[content_idx].coverage;
        let (quads, quad_count) = self.child_trees[sub_tree_idx].get_quads(uv_box);
        if quad_count == 0 {
            let can_split = current_depth < self.max_depth;
            if !can_split
                || self.child_trees[sub_tree_idx].content_indices.len() < self.node_capacity
            {
                self.child_trees[sub_tree_idx]
                    .content_indices
                    .push(content_idx);
            } else {
                self.split(sub_tree_idx);
                self.insert_element(sub_tree_idx, content_idx, current_depth);
            }
        } else if quad_count == 1 {
            self.insert_element(quads[0] as usize, content_idx, current_depth + 1);
        } else {
            let parent_area = self.child_trees[sub_tree_idx].coverage.get_area();
            let ratio = if parent_area > 0.0 {
                uv_box.get_area() / parent_area
            } else {
                1.0
            };
            if ratio > NIAGARA_UV_QUADTREE_DUPLICATE_THRESHOLD {
                self.child_trees[sub_tree_idx]
                    .content_indices
                    .push(content_idx);
            } else {
                for &quad_idx in quads.iter().take(quad_count) {
                    self.insert_element(quad_idx as usize, content_idx, current_depth + 1);
                }
            }
        }
    }
}
