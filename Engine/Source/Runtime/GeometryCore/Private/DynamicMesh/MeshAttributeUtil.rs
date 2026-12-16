use crate::dynamic_mesh_overlay::{FDynamicMeshNormalOverlay, FDynamicMeshUVOverlay};
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::INVALID_ID;

/// Inclusive integer value interval matching UE 6 FInterval1i.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FInterval1i {
    pub min: i32,
    pub max: i32,
}

impl FInterval1i {
    /// Construct an empty interval ready to be expanded via `contain`.
    pub fn empty() -> Self {
        Self {
            min: i32::MAX,
            max: i32::MIN,
        }
    }

    /// Expand this interval to contain `value`.
    pub fn contain(&mut self, value: i32) {
        if value < self.min {
            self.min = value;
        }
        if value > self.max {
            self.max = value;
        }
    }
}

/// Output maps produced by compacting integer triangle attributes matching UE 6 CompactAttributeValues.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FCompactAttributeResult {
    pub old_range: Option<FInterval1i>,
    pub new_max_value: i32,
    pub old_to_new: Vec<i32>,
    pub new_to_old: Vec<i32>,
    pub was_compact: bool,
}

/// Remap non-negative per-triangle integer attributes into a compact contiguous `0..N` range.
pub fn compact_attribute_values(
    mesh: &FDynamicMesh3,
    triangle_attrib: &mut [i32],
) -> Option<FCompactAttributeResult> {
    let mut range = FInterval1i::empty();
    let mut any_tri = false;
    for tid in 0..mesh.max_triangle_id() {
        if mesh.is_triangle(tid) && (tid as usize) < triangle_attrib.len() {
            range.contain(triangle_attrib[tid as usize]);
            any_tri = true;
        }
    }
    if !any_tri || range.min < 0 {
        return None;
    }
    let max_value = range.max as usize;
    let mut old_to_new = vec![INVALID_ID; max_value + 1];
    let mut new_count = 0i32;
    for tid in 0..mesh.max_triangle_id() {
        if !mesh.is_triangle(tid) || (tid as usize) >= triangle_attrib.len() {
            continue;
        }
        let val = triangle_attrib[tid as usize];
        if old_to_new[val as usize] == INVALID_ID {
            old_to_new[val as usize] = new_count;
            new_count += 1;
        }
        let mapped = old_to_new[val as usize];
        if mapped != val {
            triangle_attrib[tid as usize] = mapped;
        }
    }
    let mut new_to_old = vec![INVALID_ID; new_count as usize];
    for (k, &mapped) in old_to_new.iter().enumerate() {
        if mapped >= 0 {
            new_to_old[mapped as usize] = k as i32;
        }
    }
    let was_compact = new_to_old.len() == old_to_new.len();
    Some(FCompactAttributeResult {
        old_range: Some(range),
        new_max_value: new_count - 1,
        old_to_new,
        new_to_old,
        was_compact,
    })
}

/// Copy per-vertex UVs from `mesh` into a split-element UV overlay matching UE 6 CopyVertexUVsToOverlay.
pub fn copy_vertex_uvs_to_overlay(
    mesh: &FDynamicMesh3,
    uv_overlay: &mut FDynamicMeshUVOverlay,
) -> bool {
    let Some(uvs) = &mesh.vertex_uvs else {
        return false;
    };
    uv_overlay.clear_elements();
    let mut v_to_elem = vec![INVALID_ID; mesh.vertices.len()];
    for vid in 0..mesh.max_vertex_id() {
        if mesh.is_vertex(vid) {
            let uv = uvs.get(vid as usize).copied().unwrap_or([0.0, 0.0]);
            v_to_elem[vid as usize] = uv_overlay.append_element(uv);
        }
    }
    for tid in 0..mesh.max_triangle_id() {
        if mesh.is_triangle(tid) {
            let tri = mesh.get_triangle(tid);
            let elem_tri = crate::index_util::FIndex3i::new(
                v_to_elem[tri.a as usize],
                v_to_elem[tri.b as usize],
                v_to_elem[tri.c as usize],
            );
            uv_overlay.set_triangle(tid, elem_tri, tri);
        }
    }
    true
}

/// Copy per-vertex normals from `mesh` into a split-element normal overlay matching UE 6 CopyVertexNormalsToOverlay.
pub fn copy_vertex_normals_to_overlay(
    mesh: &FDynamicMesh3,
    normal_overlay: &mut FDynamicMeshNormalOverlay,
) -> bool {
    let Some(normals) = &mesh.vertex_normals else {
        return false;
    };
    normal_overlay.clear_elements();
    let mut v_to_elem = vec![INVALID_ID; mesh.vertices.len()];
    for vid in 0..mesh.max_vertex_id() {
        if mesh.is_vertex(vid) {
            let n = normals
                .get(vid as usize)
                .copied()
                .unwrap_or([0.0, 0.0, 1.0]);
            v_to_elem[vid as usize] = normal_overlay.append_element(n);
        }
    }
    for tid in 0..mesh.max_triangle_id() {
        if mesh.is_triangle(tid) {
            let tri = mesh.get_triangle(tid);
            let elem_tri = crate::index_util::FIndex3i::new(
                v_to_elem[tri.a as usize],
                v_to_elem[tri.b as usize],
                v_to_elem[tri.c as usize],
            );
            normal_overlay.set_triangle(tid, elem_tri, tri);
        }
    }
    true
}
