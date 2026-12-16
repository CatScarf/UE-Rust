use crate::dynamic_mesh_attribute_set::FDynamicMeshAttributeSet;
use crate::dynamic_mesh_overlay::{
    FDynamicMeshColorOverlay, FDynamicMeshNormalOverlay, FDynamicMeshUVOverlay, TDynamicMeshOverlay,
};
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;

/// Welds duplicate split overlay elements around a vertex within configurable thresholds matching UE 6 FSplitAttributeWelder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FSplitAttributeWelder {
    pub uv_dist_sqrd_threshold: f32,
    pub normal_vec_dot_threshold: f32,
    pub tangent_vec_dot_threshold: f32,
    pub color_dist_sqrd_threshold: f32,
}

impl Default for FSplitAttributeWelder {
    /// Construct welder with UE 6 default tolerances.
    fn default() -> Self {
        Self {
            uv_dist_sqrd_threshold: 1e-6,
            normal_vec_dot_threshold: 1e-4,
            tangent_vec_dot_threshold: 1e-4,
            color_dist_sqrd_threshold: 1e-6,
        }
    }
}

impl FSplitAttributeWelder {
    /// Weld split UV, normal, tangent, and color overlay elements incident to `parent_vid`.
    pub fn weld_split_elements(
        &self,
        mesh: &FDynamicMesh3,
        attributes: &mut FDynamicMeshAttributeSet,
        parent_vid: i32,
    ) {
        if !mesh.is_vertex(parent_vid) {
            return;
        }
        for uv_overlay in &mut attributes.uv_layers {
            Self::weld_split_uvs(mesh, parent_vid, uv_overlay, self.uv_dist_sqrd_threshold);
        }
        for (idx, norm_overlay) in attributes.normal_layers.iter_mut().enumerate() {
            let dot_thresh = if idx == 0 {
                self.normal_vec_dot_threshold
            } else {
                self.tangent_vec_dot_threshold
            };
            Self::weld_split_unit_vectors(mesh, parent_vid, norm_overlay, dot_thresh, true);
        }
        if let Some(color_overlay) = &mut attributes.color_layer {
            Self::weld_split_colors(
                mesh,
                parent_vid,
                color_overlay,
                self.color_dist_sqrd_threshold,
            );
        }
    }

    /// Weld split overlay elements across every live vertex in `mesh`.
    pub fn weld_all_split_elements(
        &self,
        mesh: &FDynamicMesh3,
        attributes: &mut FDynamicMeshAttributeSet,
    ) {
        for vid in 0..mesh.max_vertex_id() {
            if mesh.is_vertex(vid) {
                self.weld_split_elements(mesh, attributes, vid);
            }
        }
    }

    /// Weld UV overlay elements at `parent_vid` whose squared Euclidean distance is `<= threshold`.
    pub fn weld_split_uvs(
        mesh: &FDynamicMesh3,
        parent_vid: i32,
        overlay: &mut FDynamicMeshUVOverlay,
        uv_dist_sqrd_threshold: f32,
    ) {
        let threshold = uv_dist_sqrd_threshold.max(0.0);
        weld_splits(mesh, parent_vid, overlay, |ov, eid, oeid| {
            let (Some(a), Some(b)) = (ov.get_element(eid), ov.get_element(oeid)) else {
                return false;
            };
            let dx = a[0] - b[0];
            let dy = a[1] - b[1];
            dx * dx + dy * dy <= threshold
        });
    }

    /// Weld unit-vector overlay elements at `parent_vid` whose `|1 - dot|` is `<= dot_threshold`.
    pub fn weld_split_unit_vectors(
        mesh: &FDynamicMesh3,
        parent_vid: i32,
        overlay: &mut FDynamicMeshNormalOverlay,
        dot_threshold: f32,
        merge_zero_vectors: bool,
    ) {
        weld_splits(mesh, parent_vid, overlay, |ov, eid, oeid| {
            let (Some(a), Some(b)) = (ov.get_element(eid), ov.get_element(oeid)) else {
                return false;
            };
            let na = try_normalize3(a);
            let nb = try_normalize3(b);
            if dot_threshold >= 0.0
                && let (Some(va), Some(vb)) = (na, nb)
            {
                let cos_angle = va[0] * vb[0] + va[1] * vb[1] + va[2] * vb[2];
                return va == vb || (1.0 - cos_angle).abs() <= dot_threshold;
            }
            merge_zero_vectors && na.is_none() && nb.is_none()
        });
    }

    /// Weld RGBA color overlay elements at `parent_vid` whose squared 4D distance is `<= threshold`.
    pub fn weld_split_colors(
        mesh: &FDynamicMesh3,
        parent_vid: i32,
        overlay: &mut FDynamicMeshColorOverlay,
        color_dist_sqrd_threshold: f32,
    ) {
        let threshold = color_dist_sqrd_threshold.max(0.0);
        weld_splits(mesh, parent_vid, overlay, |ov, eid, oeid| {
            let (Some(a), Some(b)) = (ov.get_element(eid), ov.get_element(oeid)) else {
                return false;
            };
            let d0 = a[0] - b[0];
            let d1 = a[1] - b[1];
            let d2 = a[2] - b[2];
            let d3 = a[3] - b[3];
            d0 * d0 + d1 * d1 + d2 * d2 + d3 * d3 <= threshold
        });
    }
}

/// Pairwise O(n^2) split-element merger around `parent_vid` matching UE 6 WeldSplits.
fn weld_splits<const N: usize, F>(
    mesh: &FDynamicMesh3,
    parent_vid: i32,
    overlay: &mut TDynamicMeshOverlay<N>,
    should_weld: F,
) where
    F: Fn(&TDynamicMeshOverlay<N>, i32, i32) -> bool,
{
    if !mesh.is_vertex(parent_vid) {
        return;
    }
    let incident_tris = FDynamicMeshQueries::get_vtx_triangles(mesh, parent_vid);
    let mut elem_ids = Vec::new();
    for &tid in &incident_tris {
        if !overlay.is_set_triangle(tid) {
            continue;
        }
        let tri = mesh.get_triangle(tid);
        let et = overlay.get_triangle(tid);
        for c in 0..3 {
            if tri.get(c) == parent_vid {
                let eid = et.get(c);
                if overlay.is_element(eid) && !elem_ids.contains(&eid) {
                    elem_ids.push(eid);
                }
            }
        }
    }
    let n = elem_ids.len();
    let mut consumed = vec![false; n];
    for i in 0..n {
        if consumed[i] {
            continue;
        }
        let eid = elem_ids[i];
        for j in (i + 1)..n {
            if consumed[j] {
                continue;
            }
            let oeid = elem_ids[j];
            if should_weld(overlay, eid, oeid) {
                consumed[j] = true;
                for &tid in &incident_tris {
                    if !overlay.is_set_triangle(tid) {
                        continue;
                    }
                    let mut tri_elems = overlay.get_triangle(tid);
                    let mut updated = false;
                    for c in 0..3 {
                        if tri_elems.get(c) == oeid {
                            match c {
                                0 => tri_elems.a = eid,
                                1 => tri_elems.b = eid,
                                _ => tri_elems.c = eid,
                            }
                            updated = true;
                        }
                    }
                    if updated {
                        overlay.set_triangle(tid, tri_elems, mesh.get_triangle(tid));
                    }
                }
                if overlay.is_element(oeid) {
                    overlay.element_valid[oeid as usize] = false;
                }
            }
        }
    }
}

/// Normalize a 3D `f32` vector, returning `None` when nearly zero.
fn try_normalize3(v: [f32; 3]) -> Option<[f32; 3]> {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq <= 1e-16 {
        return None;
    }
    let inv = 1.0 / len_sq.sqrt();
    Some([v[0] * inv, v[1] * inv, v[2] * inv])
}
