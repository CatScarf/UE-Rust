use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::index_util::{FIndex3i, INVALID_ID};
use crate::math_util::FMathd;

/// Planar region edge-collapse simplifier matching UE 6 FLocalPlanarSimplify.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FLocalPlanarSimplify {
    pub simplify_along_new_edges_only: bool,
    pub preserve_triangle_groups: bool,
    pub dot_tolerance: f64,
    pub try_to_improve_tri_quality_threshold: f64,
}

impl Default for FLocalPlanarSimplify {
    /// Construct a planar simplifier with UE 6 default normal-dot tolerance (`0.9999`).
    fn default() -> Self {
        Self {
            simplify_along_new_edges_only: false,
            preserve_triangle_groups: true,
            dot_tolerance: 0.9999,
            try_to_improve_tri_quality_threshold: 0.25,
        }
    }
}

impl FLocalPlanarSimplify {
    /// Return `(is_flat, first_normal)` checking whether all triangles around `vid` share the same normal within `dot_tolerance`.
    pub fn is_flat(mesh: &FDynamicMesh3, vid: i32, dot_tolerance: f64) -> (bool, [f64; 3]) {
        let tris = FDynamicMeshQueries::get_vtx_triangles(mesh, vid);
        let Some(&first_tid) = tris.first() else {
            return (true, [0.0, 0.0, 1.0]);
        };
        let first_n = FDynamicMeshQueries::get_tri_normal(mesh, first_tid);
        let flat = tris.iter().skip(1).all(|&tid| {
            FMathd::dot3(FDynamicMeshQueries::get_tri_normal(mesh, tid), first_n) >= dot_tolerance
        });
        (flat, first_n)
    }

    /// Return `(is_developable, is_flat, normal_a)` checking whether collapsing `vid` along `eid` stays on at most two planes.
    pub fn is_developable_along_edge(
        mesh: &FDynamicMesh3,
        eid: i32,
        vid: i32,
        dot_tolerance: f64,
    ) -> (bool, bool, [f64; 3]) {
        if !mesh.is_edge(eid) {
            return (false, false, [0.0, 0.0, 1.0]);
        }
        let et = mesh.edges[eid as usize].tri;
        let normal_a = FDynamicMeshQueries::get_tri_normal(mesh, et.a);
        let mut is_flat = true;
        let mut normal_b = normal_a;
        if et.b != INVALID_ID {
            normal_b = FDynamicMeshQueries::get_tri_normal(mesh, et.b);
            if FMathd::dot3(normal_a, normal_b) < dot_tolerance {
                is_flat = false;
            }
        }
        let mut developable = true;
        for tid in FDynamicMeshQueries::get_vtx_triangles(mesh, vid) {
            if tid == et.a || tid == et.b {
                continue;
            }
            let n = FDynamicMeshQueries::get_tri_normal(mesh, tid);
            let matches_a = FMathd::dot3(n, normal_a) >= dot_tolerance;
            let matches_b = !is_flat && FMathd::dot3(n, normal_b) >= dot_tolerance;
            if !matches_a && !matches_b {
                developable = false;
                break;
            }
        }
        (developable, is_flat && developable, normal_a)
    }

    /// Check manifold link condition so edge collapse never creates duplicate or non-manifold edges.
    fn violates_link_condition(mesh: &FDynamicMesh3, eid: i32, remove_v: i32, keep_v: i32) -> bool {
        let e = mesh.edges[eid as usize];
        let expected_shared = if e.tri.b != INVALID_ID {
            2usize
        } else {
            1usize
        };
        let mut nbr_remove = Vec::new();
        for tid in FDynamicMeshQueries::get_vtx_triangles(mesh, remove_v) {
            let tri = mesh.get_triangle(tid);
            for v in [tri.a, tri.b, tri.c] {
                if v != remove_v && v != keep_v && !nbr_remove.contains(&v) {
                    nbr_remove.push(v);
                }
            }
        }
        let mut shared = 0usize;
        for tid in FDynamicMeshQueries::get_vtx_triangles(mesh, keep_v) {
            let tri = mesh.get_triangle(tid);
            for v in [tri.a, tri.b, tri.c] {
                if v != remove_v && v != keep_v && nbr_remove.contains(&v) {
                    nbr_remove.retain(|&x| x != v);
                    shared += 1;
                }
            }
        }
        shared != expected_shared
    }

    /// Test whether collapsing `remove_v` onto `keep_v` would invert any remaining incident triangle.
    pub fn collapse_would_hurt_triangle_quality(
        mesh: &FDynamicMesh3,
        remove_v: i32,
        keep_v: i32,
    ) -> bool {
        let keep_pos = mesh.get_vertex(keep_v);
        for tid in FDynamicMeshQueries::get_vtx_triangles(mesh, remove_v) {
            let tri = mesh.get_triangle(tid);
            if tri.contains(keep_v) {
                continue;
            }
            let old_n = FDynamicMeshQueries::get_tri_normal(mesh, tid);
            let mut verts = [
                mesh.get_vertex(tri.a),
                mesh.get_vertex(tri.b),
                mesh.get_vertex(tri.c),
            ];
            for (c, v_slot) in verts.iter_mut().enumerate() {
                if tri.get(c) == remove_v {
                    *v_slot = keep_pos;
                }
            }
            let new_n = FMathd::triangle_normal(verts[0], verts[1], verts[2]);
            if FMathd::dot3(new_n, old_n) < 1.0e-5 {
                return true;
            }
        }
        false
    }

    /// Collapse flat redundant edges in `candidate_edges`, returning the count of collapsed edges.
    pub fn simplify_along_edges(&self, mesh: &mut FDynamicMesh3, candidate_edges: &[i32]) -> usize {
        let mut collapsed = 0usize;
        for &eid in candidate_edges {
            if !mesh.is_edge(eid) {
                continue;
            }
            let e = mesh.edges[eid as usize];
            let (remove_v, keep_v) = (e.vert.b, e.vert.a);
            if FDynamicMeshQueries::is_boundary_vertex(mesh, remove_v) {
                continue;
            }
            let (developable, _, _) =
                Self::is_developable_along_edge(mesh, eid, remove_v, self.dot_tolerance);
            if !developable
                || Self::violates_link_condition(mesh, eid, remove_v, keep_v)
                || Self::collapse_would_hurt_triangle_quality(mesh, remove_v, keep_v)
            {
                continue;
            }
            let incident = FDynamicMeshQueries::get_vtx_triangles(mesh, remove_v);
            let mut rebuilt = Vec::new();
            for &tid in &incident {
                let tri = mesh.get_triangle(tid);
                if tri.contains(keep_v) {
                    continue;
                }
                let gid = mesh
                    .triangle_groups
                    .as_ref()
                    .and_then(|g| g.get(tid as usize).copied())
                    .unwrap_or(0);
                let mapped = FIndex3i::new(
                    if tri.a == remove_v { keep_v } else { tri.a },
                    if tri.b == remove_v { keep_v } else { tri.b },
                    if tri.c == remove_v { keep_v } else { tri.c },
                );
                rebuilt.push((mapped, gid));
            }
            for &tid in &incident {
                mesh.remove_triangle(tid, false);
            }
            for (tri, gid) in rebuilt {
                mesh.append_triangle(tri, gid);
            }
            collapsed += 1;
        }
        collapsed
    }
}
