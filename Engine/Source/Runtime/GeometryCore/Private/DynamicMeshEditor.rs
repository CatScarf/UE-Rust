use crate::dynamic_mesh_attribute_set::FDynamicMeshAttributeSet;
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::index_util::{FIndex3i, INVALID_ID};
use crate::mesh_index_mappings::FMeshIndexMappings;
use std::collections::{BTreeMap, BTreeSet};

/// Output record for triangle stitching / duplicate / append operations matching UE 6 FDynamicMeshEditResult.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FDynamicMeshEditResult {
    pub new_vertices: Vec<i32>,
    pub new_triangles: Vec<i32>,
    pub new_groups: Vec<i32>,
}

/// High-level topological editor for FDynamicMesh3 matching UE 6 FDynamicMeshEditor.
pub struct FDynamicMeshEditor<'a> {
    pub mesh: &'a mut FDynamicMesh3,
}

impl<'a> FDynamicMeshEditor<'a> {
    /// Construct an editor operating on `mesh`.
    pub fn new(mesh: &'a mut FDynamicMesh3) -> Self {
        Self { mesh }
    }

    /// Append all live vertices and triangles of `append_mesh` into `self.mesh`, populating `mappings`.
    pub fn append_mesh(
        &mut self,
        append_mesh: &FDynamicMesh3,
        mappings: &mut FMeshIndexMappings,
    ) -> bool {
        for vid in 0..append_mesh.max_vertex_id() {
            if append_mesh.is_vertex(vid) {
                let new_vid = self.mesh.append_vertex(append_mesh.get_vertex(vid));
                mappings.set_vertex(vid, new_vid);
            }
        }
        let mut group_remap = BTreeMap::new();
        for tid in 0..append_mesh.max_triangle_id() {
            if !append_mesh.is_triangle(tid) {
                continue;
            }
            let tri = append_mesh.get_triangle(tid);
            let mapped = FIndex3i::new(
                mappings.get_new_vertex(tri.a),
                mappings.get_new_vertex(tri.b),
                mappings.get_new_vertex(tri.c),
            );
            let old_g = append_mesh
                .triangle_groups
                .as_ref()
                .and_then(|g| g.get(tid as usize).copied())
                .unwrap_or(0);
            let new_g = *group_remap.entry(old_g).or_insert_with(|| {
                let g = self.mesh.allocate_triangle_group();
                mappings.set_group(old_g, g);
                g
            });
            let new_tid = self.mesh.append_triangle(mapped, new_g);
            if new_tid >= 0 {
                mappings.set_triangle(tid, new_tid);
            }
        }
        true
    }

    /// Remove all triangles in `triangles`, optionally removing newly isolated vertices.
    pub fn remove_triangles(&mut self, triangles: &[i32], remove_isolated_verts: bool) -> bool {
        let mut all_ok = true;
        for &tid in triangles {
            if !self.mesh.remove_triangle(tid, remove_isolated_verts) {
                all_ok = false;
            }
        }
        all_ok
    }

    /// Duplicate `triangles` into new disconnected vertices and triangles, returning the new IDs.
    pub fn duplicate_triangles(
        &mut self,
        triangles: &[i32],
        mappings: &mut FMeshIndexMappings,
    ) -> FDynamicMeshEditResult {
        let mut result = FDynamicMeshEditResult::default();
        let mut vert_map = BTreeMap::new();
        for &tid in triangles {
            if !self.mesh.is_triangle(tid) {
                continue;
            }
            let tri = self.mesh.get_triangle(tid);
            for v in [tri.a, tri.b, tri.c] {
                vert_map.entry(v).or_insert_with(|| {
                    let nv = self.mesh.append_vertex(self.mesh.get_vertex(v));
                    mappings.set_vertex(v, nv);
                    result.new_vertices.push(nv);
                    nv
                });
            }
        }
        for &tid in triangles {
            if !self.mesh.is_triangle(tid) {
                continue;
            }
            let tri = self.mesh.get_triangle(tid);
            let mapped = FIndex3i::new(vert_map[&tri.a], vert_map[&tri.b], vert_map[&tri.c]);
            let gid = self.mesh.allocate_triangle_group();
            let nt = self.mesh.append_triangle(mapped, gid);
            if nt >= 0 {
                mappings.set_triangle(tid, nt);
                result.new_triangles.push(nt);
            }
        }
        result
    }

    /// Stitch two equal-length boundary vertex loops `loop_a` and `loop_b` with quad strips (2 triangles per segment).
    pub fn stitch_vertex_loops_minimal(
        &mut self,
        loop_a: &[i32],
        loop_b: &[i32],
    ) -> Option<FDynamicMeshEditResult> {
        let n = loop_a.len();
        if n < 3 || loop_b.len() != n {
            return None;
        }
        let mut result = FDynamicMeshEditResult::default();
        let gid = self.mesh.allocate_triangle_group();
        result.new_groups.push(gid);
        for i in 0..n {
            let a0 = loop_a[i];
            let a1 = loop_a[(i + 1) % n];
            let b0 = loop_b[i];
            let b1 = loop_b[(i + 1) % n];
            let t0 = self.mesh.append_triangle(FIndex3i::new(a0, b0, b1), gid);
            let t1 = self.mesh.append_triangle(FIndex3i::new(a0, b1, a1), gid);
            if t0 >= 0 {
                result.new_triangles.push(t0);
            }
            if t1 >= 0 {
                result.new_triangles.push(t1);
            }
        }
        Some(result)
    }

    /// Disconnect `triangles` from adjacent unselected triangles by duplicating shared boundary vertices.
    pub fn disconnect_triangles(
        &mut self,
        triangles: &[i32],
        handle_boundary_verts: bool,
    ) -> FDynamicMeshEditResult {
        let mut result = FDynamicMeshEditResult::default();
        let tri_set: BTreeSet<i32> = triangles
            .iter()
            .copied()
            .filter(|&t| self.mesh.is_triangle(t))
            .collect();
        let mut verts_to_split = BTreeSet::new();
        for &tid in &tri_set {
            let tri = self.mesh.get_triangle(tid);
            for vid in [tri.a, tri.b, tri.c] {
                let incident = FDynamicMeshQueries::get_vtx_triangles(self.mesh, vid);
                let touches_outside = incident.iter().any(|t| !tri_set.contains(t));
                if touches_outside
                    || (handle_boundary_verts
                        && FDynamicMeshQueries::is_boundary_vertex(self.mesh, vid))
                {
                    verts_to_split.insert(vid);
                }
            }
        }
        let mut remap = BTreeMap::new();
        for vid in verts_to_split {
            let nv = self.mesh.append_vertex(self.mesh.get_vertex(vid));
            remap.insert(vid, nv);
            result.new_vertices.push(nv);
        }
        let mut saved = Vec::new();
        for &tid in &tri_set {
            let tri = self.mesh.get_triangle(tid);
            let gid = self
                .mesh
                .triangle_groups
                .as_ref()
                .and_then(|g| g.get(tid as usize).copied())
                .unwrap_or(0);
            saved.push((tid, tri, gid));
        }
        for &(tid, _, _) in &saved {
            self.mesh.remove_triangle(tid, false);
        }
        for &(_, tri, gid) in &saved {
            let mapped = FIndex3i::new(
                remap.get(&tri.a).copied().unwrap_or(tri.a),
                remap.get(&tri.b).copied().unwrap_or(tri.b),
                remap.get(&tri.c).copied().unwrap_or(tri.c),
            );
            let nt = self.mesh.append_triangle(mapped, gid);
            if nt >= 0 {
                result.new_triangles.push(nt);
            }
        }
        result
    }

    /// Create overlay UV/normal seams along `seam_edges` by splitting shared overlay elements on one side.
    pub fn create_seams_at_edges(
        &self,
        seam_edges: &BTreeSet<i32>,
        attributes: &mut FDynamicMeshAttributeSet,
    ) -> Vec<i32> {
        let mut added = Vec::new();
        let Some(uv_overlay) = attributes.uv_layers.first_mut() else {
            return added;
        };
        for &eid in seam_edges {
            if !self.mesh.is_edge(eid) {
                continue;
            }
            let e = self.mesh.edges[eid as usize];
            if e.tri.b == INVALID_ID || !uv_overlay.is_set_triangle(e.tri.b) {
                continue;
            }
            let tb = e.tri.b;
            let tri_b = self.mesh.get_triangle(tb);
            let mut uv_b = uv_overlay.get_triangle(tb);
            let mut changed = false;
            for c in 0..3 {
                let v = tri_b.get(c);
                if v == e.vert.a || v == e.vert.b {
                    let old_elem = uv_b.get(c);
                    if let Some(val) = uv_overlay.get_element(old_elem) {
                        let new_elem = uv_overlay.append_element(val);
                        added.push(new_elem);
                        match c {
                            0 => uv_b.a = new_elem,
                            1 => uv_b.b = new_elem,
                            _ => uv_b.c = new_elem,
                        }
                        changed = true;
                    }
                }
            }
            if changed {
                uv_overlay.set_triangle(tb, uv_b, tri_b);
            }
        }
        added
    }
}
