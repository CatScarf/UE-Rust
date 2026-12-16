use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::{FIndex2i, FIndex3i, INVALID_ID};
use std::collections::BTreeSet;

/// Collect unique live vertex IDs referenced by `triangle_ids` matching UE 6 TriangleToVertexIDs.
pub fn triangle_to_vertex_ids(mesh: &FDynamicMesh3, triangle_ids: &[i32]) -> Vec<i32> {
    if triangle_ids.len() < 25 {
        let mut out = Vec::new();
        for &tid in triangle_ids {
            if mesh.is_triangle(tid) {
                let tri = mesh.get_triangle(tid);
                for v in [tri.a, tri.b, tri.c] {
                    if !out.contains(&v) {
                        out.push(v);
                    }
                }
            }
        }
        return out;
    }
    let mut set = BTreeSet::new();
    for &tid in triangle_ids {
        if mesh.is_triangle(tid) {
            let tri = mesh.get_triangle(tid);
            set.insert(tri.a);
            set.insert(tri.b);
            set.insert(tri.c);
        }
    }
    set.into_iter().collect()
}

/// Collect all triangles in the one-ring neighborhood of `vertex_ids` matching UE 6 VertexToTriangleOneRing.
pub fn vertex_to_triangle_one_ring(mesh: &FDynamicMesh3, vertex_ids: &[i32]) -> BTreeSet<i32> {
    let mut out = BTreeSet::new();
    for &vid in vertex_ids {
        if !mesh.is_vertex(vid) {
            continue;
        }
        for eid in mesh.vertex_edge_lists.values(vid as usize) {
            if !mesh.is_edge(eid) {
                continue;
            }
            let et = mesh.edges[eid as usize].tri;
            if et.a != INVALID_ID {
                out.insert(et.a);
            }
            if et.b != INVALID_ID {
                out.insert(et.b);
            }
        }
    }
    out
}

/// Find the two edges of `triangle_id` incident to `vertex_id` matching UE 6 FindVertexEdgesInTriangle.
pub fn find_vertex_edges_in_triangle(
    mesh: &FDynamicMesh3,
    triangle_id: i32,
    vertex_id: i32,
) -> FIndex2i {
    if !mesh.is_triangle(triangle_id) {
        return FIndex2i::invalid();
    }
    let tv = mesh.get_triangle(triangle_id);
    let te = mesh.get_tri_edges(triangle_id);
    for j in 0..3 {
        if tv.get(j) == vertex_id {
            let prev = if j == 0 { 2 } else { j - 1 };
            return FIndex2i::new(te.get(prev), te.get(j));
        }
    }
    FIndex2i::invalid()
}

/// Return the edge ID shared by `triangle0` and `triangle1`, or `INVALID_ID`.
pub fn find_shared_edge_in_triangles(mesh: &FDynamicMesh3, triangle0: i32, triangle1: i32) -> i32 {
    if !mesh.is_triangle(triangle0) || !mesh.is_triangle(triangle1) {
        return INVALID_ID;
    }
    let e0 = mesh.get_tri_edges(triangle0);
    let e1 = mesh.get_tri_edges(triangle1);
    for j in 0..3 {
        let eid = e0.get(j);
        if e1.contains(eid) {
            return eid;
        }
    }
    INVALID_ID
}

/// Step around `vertex_id` from `cur_tri` (avoiding `prev_tri`) across an allowed shared edge.
pub fn find_next_adjacent_triangle_around_vtx<F>(
    mesh: &FDynamicMesh3,
    vertex_id: i32,
    cur_tri: i32,
    prev_tri: i32,
    mut allow_edge: F,
) -> FIndex3i
where
    F: FnMut(i32, i32, i32) -> bool,
{
    let edges = find_vertex_edges_in_triangle(mesh, cur_tri, vertex_id);
    for eid in [edges.a, edges.b] {
        if !mesh.is_edge(eid) {
            continue;
        }
        let et = mesh.edges[eid as usize].tri;
        let other = if et.a == cur_tri { et.b } else { et.a };
        if other != INVALID_ID && other != prev_tri && allow_edge(cur_tri, other, eid) {
            return FIndex3i::new(other, eid, cur_tri);
        }
    }
    FIndex3i::invalid()
}

/// Partition triangles around a boundary vertex across `split_edge_id` into two contiguous fans.
pub fn split_boundary_vertex_triangles_into_subsets(
    mesh: &FDynamicMesh3,
    vertex_id: i32,
    split_edge_id: i32,
) -> Option<(Vec<i32>, Vec<i32>)> {
    if !mesh.is_vertex(vertex_id) || !mesh.is_edge(split_edge_id) {
        return None;
    }
    let start_tris = mesh.edges[split_edge_id as usize].tri;
    if start_tris.b == INVALID_ID {
        return None;
    }
    let mut sets = [Vec::new(), Vec::new()];
    for (si, set) in sets.iter_mut().enumerate() {
        let start_tri = if si == 0 { start_tris.a } else { start_tris.b };
        let other_tri = if si == 0 { start_tris.b } else { start_tris.a };
        set.push(start_tri);
        let mut cur_tri = start_tri;
        let mut prev_tri = other_tri;
        loop {
            let next = find_next_adjacent_triangle_around_vtx(
                mesh,
                vertex_id,
                cur_tri,
                prev_tri,
                |_, _, eid| eid != split_edge_id,
            );
            if next.a == INVALID_ID {
                break;
            }
            if next.a == other_tri {
                return None;
            }
            set.push(next.a);
            prev_tri = cur_tri;
            cur_tri = next.a;
        }
    }
    let [s0, s1] = sets;
    (!s0.is_empty() && !s1.is_empty()).then_some((s0, s1))
}

/// Partition triangles around an interior vertex across two split edges into two contiguous fans.
pub fn split_interior_vertex_triangles_into_subsets(
    mesh: &FDynamicMesh3,
    vertex_id: i32,
    split_edge_id0: i32,
    split_edge_id1: i32,
) -> Option<(Vec<i32>, Vec<i32>)> {
    if !mesh.is_vertex(vertex_id) || !mesh.is_edge(split_edge_id0) || !mesh.is_edge(split_edge_id1)
    {
        return None;
    }
    let start_tris = mesh.edges[split_edge_id1 as usize].tri;
    if start_tris.b < 0 {
        return None;
    }
    let mut sets = [Vec::new(), Vec::new()];
    for (si, set) in sets.iter_mut().enumerate() {
        let start_tri = if si == 0 { start_tris.a } else { start_tris.b };
        let other_tri = if si == 0 { start_tris.b } else { start_tris.a };
        set.push(start_tri);
        let mut cur_tri = start_tri;
        let mut prev_tri = other_tri;
        loop {
            let next = find_next_adjacent_triangle_around_vtx(
                mesh,
                vertex_id,
                cur_tri,
                prev_tri,
                |_, _, eid| eid != split_edge_id0 && eid != split_edge_id1,
            );
            if next.a == INVALID_ID {
                break;
            }
            if next.a == other_tri {
                return None;
            }
            set.push(next.a);
            prev_tri = cur_tri;
            cur_tri = next.a;
        }
    }
    let [s0, s1] = sets;
    (!s0.is_empty() && !s1.is_empty()).then_some((s0, s1))
}
