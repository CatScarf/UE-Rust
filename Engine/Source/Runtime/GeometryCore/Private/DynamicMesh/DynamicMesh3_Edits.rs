use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::{FIndex2i, FIndex3i, INVALID_ID, find_tri_other_vtx};
use crate::math_util::FMathd;

/// Result of a topological edge split matching UE 6 FDynamicMesh3::FEdgeSplitInfo.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FEdgeSplitInfo {
    pub original_edge: i32,
    pub new_vertex: i32,
    pub original_vertices: FIndex2i,
    pub new_triangles: FIndex2i,
}

/// Result of a topological edge flip matching UE 6 FDynamicMesh3::FEdgeFlipInfo.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FEdgeFlipInfo {
    pub edge_id: i32,
    pub original_verts: FIndex2i,
    pub opposing_verts: FIndex2i,
    pub triangles: FIndex2i,
}

/// Result of poking a triangle center matching UE 6 FDynamicMesh3::FPokeTriangleInfo.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FPokeTriangleInfo {
    pub original_triangle: i32,
    pub new_vertex: i32,
    pub new_triangles: [i32; 3],
}

/// Topological edit operations on FDynamicMesh3 matching UE 6 DynamicMesh3_Edits.cpp.
pub struct FDynamicMeshEdits;

impl FDynamicMeshEdits {
    /// Split edge `eid` at interpolation factor `split_param` in `(0, 1)`, subdividing 1 or 2 incident triangles.
    pub fn split_edge(
        mesh: &mut FDynamicMesh3,
        eid: i32,
        split_param: f64,
    ) -> Option<FEdgeSplitInfo> {
        if !mesh.is_edge(eid) {
            return None;
        }
        let edge = mesh.edges[eid as usize];
        let va = edge.vert.a;
        let vb = edge.vert.b;
        let t0 = edge.tri.a;
        let t1 = edge.tri.b;
        let p_new = FMathd::lerp3(mesh.get_vertex(va), mesh.get_vertex(vb), split_param);
        let new_v = mesh.append_vertex(p_new);

        let tri0 = mesh.get_triangle(t0);
        let c0 = find_tri_other_vtx(va, vb, tri0);
        let g0 = mesh
            .triangle_groups
            .as_ref()
            .and_then(|g| g.get(t0 as usize).copied())
            .unwrap_or(0);
        let tri1_opt = (t1 != INVALID_ID).then(|| {
            let tri1 = mesh.get_triangle(t1);
            let c1 = find_tri_other_vtx(va, vb, tri1);
            let g1 = mesh
                .triangle_groups
                .as_ref()
                .and_then(|g| g.get(t1 as usize).copied())
                .unwrap_or(0);
            (tri1, c1, g1)
        });

        mesh.remove_triangle(t0, false);
        if t1 != INVALID_ID {
            mesh.remove_triangle(t1, false);
        }

        let (a0, b0) = ordered_edge_in_tri(va, vb, tri0);
        let nt0 = mesh.append_triangle(FIndex3i::new(a0, new_v, c0), g0);
        let _nt0b = mesh.append_triangle(FIndex3i::new(new_v, b0, c0), g0);
        let mut nt1 = INVALID_ID;
        if let Some((tri1, c1, g1)) = tri1_opt {
            let (a1, b1) = ordered_edge_in_tri(va, vb, tri1);
            nt1 = mesh.append_triangle(FIndex3i::new(a1, new_v, c1), g1);
            let _nt1b = mesh.append_triangle(FIndex3i::new(new_v, b1, c1), g1);
        }

        Some(FEdgeSplitInfo {
            original_edge: eid,
            new_vertex: new_v,
            original_vertices: FIndex2i::new(va, vb),
            new_triangles: FIndex2i::new(nt0, nt1),
        })
    }

    /// Flip interior manifold edge `eid` to connect its two opposing vertices.
    pub fn flip_edge(mesh: &mut FDynamicMesh3, eid: i32) -> Option<FEdgeFlipInfo> {
        if !mesh.is_edge(eid) {
            return None;
        }
        let edge = mesh.edges[eid as usize];
        let t0 = edge.tri.a;
        let t1 = edge.tri.b;
        if t0 == INVALID_ID || t1 == INVALID_ID {
            return None;
        }
        let va = edge.vert.a;
        let vb = edge.vert.b;
        let tri0 = mesh.get_triangle(t0);
        let tri1 = mesh.get_triangle(t1);
        let c = find_tri_other_vtx(va, vb, tri0);
        let d = find_tri_other_vtx(va, vb, tri1);
        if c == d || mesh.find_edge(c, d) != INVALID_ID {
            return None;
        }
        let g0 = mesh
            .triangle_groups
            .as_ref()
            .and_then(|g| g.get(t0 as usize).copied())
            .unwrap_or(0);
        let g1 = mesh
            .triangle_groups
            .as_ref()
            .and_then(|g| g.get(t1 as usize).copied())
            .unwrap_or(0);
        let (a0, b0) = ordered_edge_in_tri(va, vb, tri0);
        mesh.remove_triangle(t0, false);
        mesh.remove_triangle(t1, false);
        let nt0 = mesh.append_triangle(FIndex3i::new(c, d, b0), g0);
        let nt1 = mesh.append_triangle(FIndex3i::new(d, c, a0), g1);
        let new_eid = mesh.find_edge(c, d);
        Some(FEdgeFlipInfo {
            edge_id: new_eid,
            original_verts: FIndex2i::new(va, vb),
            opposing_verts: FIndex2i::new(c, d),
            triangles: FIndex2i::new(nt0, nt1),
        })
    }

    /// Poke triangle `tid` at barycentric coordinates `bary`, splitting it into 3 triangles.
    pub fn poke_triangle(
        mesh: &mut FDynamicMesh3,
        tid: i32,
        bary: [f64; 3],
    ) -> Option<FPokeTriangleInfo> {
        if !mesh.is_triangle(tid) {
            return None;
        }
        let tri = mesh.get_triangle(tid);
        let pa = mesh.get_vertex(tri.a);
        let pb = mesh.get_vertex(tri.b);
        let pc = mesh.get_vertex(tri.c);
        let pos = [
            pa[0] * bary[0] + pb[0] * bary[1] + pc[0] * bary[2],
            pa[1] * bary[0] + pb[1] * bary[1] + pc[1] * bary[2],
            pa[2] * bary[0] + pb[2] * bary[1] + pc[2] * bary[2],
        ];
        let g = mesh
            .triangle_groups
            .as_ref()
            .and_then(|gr| gr.get(tid as usize).copied())
            .unwrap_or(0);
        mesh.remove_triangle(tid, false);
        let nv = mesh.append_vertex(pos);
        let t0 = mesh.append_triangle(FIndex3i::new(tri.a, tri.b, nv), g);
        let t1 = mesh.append_triangle(FIndex3i::new(tri.b, tri.c, nv), g);
        let t2 = mesh.append_triangle(FIndex3i::new(tri.c, tri.a, nv), g);
        Some(FPokeTriangleInfo {
            original_triangle: tid,
            new_vertex: nv,
            new_triangles: [t0, t1, t2],
        })
    }

    /// Reverse winding order of every live triangle in `mesh` (and flip vertex normals if enabled).
    pub fn reverse_orientation(mesh: &mut FDynamicMesh3, flip_normals: bool) {
        for tid in 0..mesh.triangles.len() {
            if mesh.triangle_valid[tid] {
                let tri = &mut mesh.triangles[tid];
                std::mem::swap(&mut tri.b, &mut tri.c);
                let te = &mut mesh.triangle_edges[tid];
                std::mem::swap(&mut te.a, &mut te.c);
            }
        }
        if flip_normals && let Some(normals) = &mut mesh.vertex_normals {
            for n in normals.iter_mut() {
                n[0] = -n[0];
                n[1] = -n[1];
                n[2] = -n[2];
            }
        }
        mesh.topology_timestamp += 1;
    }

    /// Build a compacted copy of `mesh` with contiguous vertex and triangle IDs.
    pub fn compact_copy(mesh: &FDynamicMesh3) -> (FDynamicMesh3, Vec<i32>, Vec<i32>) {
        let mut out = FDynamicMesh3::with_components(
            mesh.vertex_normals.is_some(),
            mesh.vertex_colors.is_some(),
            mesh.vertex_uvs.is_some(),
            mesh.triangle_groups.is_some(),
        );
        let mut v_map = vec![INVALID_ID; mesh.vertices.len()];
        for vid in 0..mesh.vertices.len() {
            if mesh.vertex_valid[vid] {
                v_map[vid] = out.append_vertex(mesh.vertices[vid]);
            }
        }
        let mut t_map = vec![INVALID_ID; mesh.triangles.len()];
        for tid in 0..mesh.triangles.len() {
            if mesh.triangle_valid[tid] {
                let tri = mesh.triangles[tid];
                let mapped = FIndex3i::new(
                    v_map[tri.a as usize],
                    v_map[tri.b as usize],
                    v_map[tri.c as usize],
                );
                let g = mesh
                    .triangle_groups
                    .as_ref()
                    .and_then(|gr| gr.get(tid).copied())
                    .unwrap_or(0);
                t_map[tid] = out.append_triangle(mapped, g);
            }
        }
        (out, v_map, t_map)
    }
}

/// Return `(va, vb)` ordered to match the directed winding of `tri`.
fn ordered_edge_in_tri(va: i32, vb: i32, tri: FIndex3i) -> (i32, i32) {
    if (tri.a == va && tri.b == vb) || (tri.b == va && tri.c == vb) || (tri.c == va && tri.a == vb)
    {
        (va, vb)
    } else {
        (vb, va)
    }
}
