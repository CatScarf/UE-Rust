use crate::niagara_mesh_uv_mapping::FMeshUvMapping;
use crate::niagara_uv_quad_tree::{FNiagaraUvBox2D, FNiagaraUvQuadTree};

/// Static mesh LOD UV buffers inspected by `FStaticMeshUvMapping`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FStaticMeshUvLodData {
    pub allow_cpu_access: bool,
    pub num_tex_coords: i32,
    pub indices: Vec<u32>,
    pub uvs: Vec<Vec<[f64; 2]>>,
}

impl FStaticMeshUvLodData {
    /// Return triangle count matching `IndexBuffer.GetNumIndices() / 3`.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Fetch the 3 vertex UVs of `tri_idx` on `uv_channel`.
    pub fn triangle_uvs(&self, tri_idx: usize, uv_channel: usize) -> Option<[[f64; 2]; 3]> {
        let channel = self.uvs.get(uv_channel)?;
        let base = tri_idx * 3;
        let i0 = *self.indices.get(base)? as usize;
        let i1 = *self.indices.get(base + 1)? as usize;
        let i2 = *self.indices.get(base + 2)? as usize;
        Some([*channel.get(i0)?, *channel.get(i1)?, *channel.get(i2)?])
    }
}

/// Static mesh UV-to-triangle spatial mapping matching UE `FStaticMeshUvMapping`.
#[derive(Clone, Debug)]
pub struct FStaticMeshUvMapping {
    pub mesh_object_id: u64,
    pub base: FMeshUvMapping,
}

impl FStaticMeshUvMapping {
    /// Construct a static mesh UV mapping for `(mesh_object_id, lod_index, uv_set_index)`.
    pub fn new(mesh_object_id: u64, lod_index: i32, uv_set_index: i32) -> Self {
        Self {
            mesh_object_id,
            base: FMeshUvMapping::new(lod_index, uv_set_index),
        }
    }

    /// Return whether mesh LOD allows CPU access and has `uv_set_index` (`IsValidMeshObject`).
    pub fn is_valid_mesh_object(
        lod_data: Option<&FStaticMeshUvLodData>,
        uv_set_index: i32,
    ) -> bool {
        let Some(lod) = lod_data else {
            return false;
        };
        lod.allow_cpu_access && uv_set_index >= 0 && lod.num_tex_coords > uv_set_index
    }

    /// Return true when `(mesh_object_id, lod_index, uv_set_index)` match (`Matches`).
    pub fn matches(&self, mesh_object_id: u64, lod_index: i32, uv_set_index: i32) -> bool {
        self.base.lod_index == lod_index
            && self.mesh_object_id == mesh_object_id
            && self.base.uv_set_index == uv_set_index
    }

    /// Populate triangle UV quadtree from `lod_data` matching `BuildQuadTree`.
    pub fn build_quad_tree(&mut self, lod_data: &FStaticMeshUvLodData) {
        self.base.release_quad_tree();
        if self.base.uv_set_index < 0 {
            return;
        }
        let ch = self.base.uv_set_index as usize;
        for tri in 0..lod_data.triangle_count() {
            if let Some(uvs) = lod_data.triangle_uvs(tri, ch) {
                self.base.insert_triangle_uvs(tri as i32, uvs);
            }
        }
    }

    /// Find all triangles overlapping `uv` within `tolerance` (`FindOverlappingTriangles`).
    pub fn find_overlapping_triangles(
        &self,
        lod_data: &FStaticMeshUvLodData,
        uv: [f64; 2],
        tolerance: f64,
    ) -> Vec<i32> {
        let frozen = self.base.freeze_quad_tree();
        let candidates = FNiagaraUvQuadTree::query_frozen_point(&frozen, uv);
        let ch = self.base.uv_set_index.max(0) as usize;
        let mut hits = Vec::new();
        for tri_idx in candidates {
            if let Some(tri_uvs) = lod_data.triangle_uvs(tri_idx as usize, ch)
                && compute_barycentric_2d(uv, tri_uvs)
                    .is_some_and(|b| b[0] >= -tolerance && b[1] >= -tolerance && b[2] >= -tolerance)
                && !hits.contains(&tri_idx)
            {
                hits.push(tri_idx);
            }
        }
        hits
    }

    /// Find first triangle containing `uv` within `tolerance` (`FindFirstTriangle`).
    pub fn find_first_triangle(
        &self,
        lod_data: &FStaticMeshUvLodData,
        uv: [f64; 2],
        tolerance: f64,
    ) -> Option<(i32, [f64; 3])> {
        let frozen = self.base.freeze_quad_tree();
        let candidates = FNiagaraUvQuadTree::query_frozen_point(&frozen, uv);
        let ch = self.base.uv_set_index.max(0) as usize;
        for tri_idx in candidates {
            if let Some(tri_uvs) = lod_data.triangle_uvs(tri_idx as usize, ch)
                && let Some(b) = compute_barycentric_2d(uv, tri_uvs)
                && b[0] >= -tolerance
                && b[1] >= -tolerance
                && b[2] >= -tolerance
            {
                return Some((tri_idx, b));
            }
        }
        None
    }

    /// Find first triangle overlapping `uv_box` and return barycentric at box center (`FindFirstTriangle`).
    pub fn find_first_triangle_in_box(
        &self,
        lod_data: &FStaticMeshUvLodData,
        uv_box: FNiagaraUvBox2D,
    ) -> Option<(i32, [f64; 3])> {
        let center = uv_box.get_center();
        let ch = self.base.uv_set_index.max(0) as usize;
        for node in &self.base.triangle_index_quad_tree.child_nodes {
            if !boxes_intersect(node.coverage, uv_box) {
                continue;
            }
            let tri_idx = node.element_index;
            if let Some(tri_uvs) = lod_data.triangle_uvs(tri_idx as usize, ch)
                && let Some(b) = compute_barycentric_2d(center, tri_uvs)
            {
                return Some((tri_idx, b));
            }
        }
        None
    }
}

/// Return true when two 2D UV bounding boxes intersect.
fn boxes_intersect(a: FNiagaraUvBox2D, b: FNiagaraUvBox2D) -> bool {
    !(a.max[0] < b.min[0] || a.min[0] > b.max[0] || a.max[1] < b.min[1] || a.min[1] > b.max[1])
}

/// Compute 2D barycentric coordinates `(w0, w1, w2)` of point `p` inside triangle `tri`.
fn compute_barycentric_2d(p: [f64; 2], tri: [[f64; 2]; 3]) -> Option<[f64; 3]> {
    let v0 = [tri[1][0] - tri[0][0], tri[1][1] - tri[0][1]];
    let v1 = [tri[2][0] - tri[0][0], tri[2][1] - tri[0][1]];
    let v2 = [p[0] - tri[0][0], p[1] - tri[0][1]];
    let denom = v0[0] * v1[1] - v1[0] * v0[1];
    if denom.abs() <= 1e-12 {
        return None;
    }
    let inv = 1.0 / denom;
    let w1 = (v2[0] * v1[1] - v1[0] * v2[1]) * inv;
    let w2 = (v0[0] * v2[1] - v2[0] * v0[1]) * inv;
    let w0 = 1.0 - w1 - w2;
    Some([w0, w1, w2])
}
