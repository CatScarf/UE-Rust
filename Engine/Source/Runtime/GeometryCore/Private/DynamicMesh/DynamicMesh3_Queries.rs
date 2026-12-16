use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::INVALID_ID;
use crate::math_util::{FAxisAlignedBox3d, FMathd};

/// Geometric and topological queries on FDynamicMesh3 matching UE 6 DynamicMesh3_Queries.cpp.
pub struct FDynamicMeshQueries;

impl FDynamicMeshQueries {
    /// Compute the tight axis-aligned bounding box of all live vertices in `mesh`.
    pub fn get_bounds(mesh: &FDynamicMesh3) -> FAxisAlignedBox3d {
        let mut aabb = FAxisAlignedBox3d::empty();
        for (vid, &pos) in mesh.vertices.iter().enumerate() {
            if mesh.vertex_valid[vid] {
                aabb.contain(pos);
            }
        }
        aabb
    }

    /// Return true when edge `eid` has only a single incident triangle.
    pub fn is_boundary_edge(mesh: &FDynamicMesh3, eid: i32) -> bool {
        mesh.is_edge(eid) && mesh.edges[eid as usize].tri.b == INVALID_ID
    }

    /// Return true when any edge incident to vertex `vid` is a boundary edge.
    pub fn is_boundary_vertex(mesh: &FDynamicMesh3, vid: i32) -> bool {
        if !mesh.is_vertex(vid) {
            return false;
        }
        mesh.vertex_edge_lists
            .values(vid as usize)
            .into_iter()
            .any(|eid| Self::is_boundary_edge(mesh, eid))
    }

    /// Return true when `mesh` is closed (zero boundary edges).
    pub fn is_closed(mesh: &FDynamicMesh3) -> bool {
        (0..mesh.edges.len())
            .all(|eid| !mesh.edge_valid[eid] || !Self::is_boundary_edge(mesh, eid as i32))
    }

    /// Return the vertex valence (number of incident live edges).
    pub fn vertex_valence(mesh: &FDynamicMesh3, vid: i32) -> usize {
        if !mesh.is_vertex(vid) {
            0
        } else {
            mesh.vertex_edge_lists.get_count(vid as usize)
        }
    }

    /// Collect all live triangle IDs incident to vertex `vid`.
    pub fn get_vtx_triangles(mesh: &FDynamicMesh3, vid: i32) -> Vec<i32> {
        if !mesh.is_vertex(vid) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for eid in mesh.vertex_edge_lists.values(vid as usize) {
            if !mesh.is_edge(eid) {
                continue;
            }
            let tris = mesh.edges[eid as usize].tri;
            if tris.a != INVALID_ID && !out.contains(&tris.a) {
                out.push(tris.a);
            }
            if tris.b != INVALID_ID && !out.contains(&tris.b) {
                out.push(tris.b);
            }
        }
        out
    }

    /// Compute the unit normal of triangle `tid`.
    pub fn get_tri_normal(mesh: &FDynamicMesh3, tid: i32) -> [f64; 3] {
        if !mesh.is_triangle(tid) {
            return [0.0, 0.0, 1.0];
        }
        let tri = mesh.triangles[tid as usize];
        FMathd::triangle_normal(
            mesh.get_vertex(tri.a),
            mesh.get_vertex(tri.b),
            mesh.get_vertex(tri.c),
        )
    }

    /// Compute the unsigned area of triangle `tid`.
    pub fn get_tri_area(mesh: &FDynamicMesh3, tid: i32) -> f64 {
        if !mesh.is_triangle(tid) {
            return 0.0;
        }
        let tri = mesh.triangles[tid as usize];
        FMathd::triangle_area(
            mesh.get_vertex(tri.a),
            mesh.get_vertex(tri.b),
            mesh.get_vertex(tri.c),
        )
    }

    /// Compute the centroid of triangle `tid`.
    pub fn get_tri_centroid(mesh: &FDynamicMesh3, tid: i32) -> [f64; 3] {
        if !mesh.is_triangle(tid) {
            return [0.0; 3];
        }
        let tri = mesh.triangles[tid as usize];
        let a = mesh.get_vertex(tri.a);
        let b = mesh.get_vertex(tri.b);
        let c = mesh.get_vertex(tri.c);
        [
            (a[0] + b[0] + c[0]) / 3.0,
            (a[1] + b[1] + c[1]) / 3.0,
            (a[2] + b[2] + c[2]) / 3.0,
        ]
    }

    /// Compute signed volume and total surface area `(volume, area)` across all live triangles.
    pub fn get_volume_and_area(mesh: &FDynamicMesh3) -> (f64, f64) {
        let mut vol6 = 0.0;
        let mut area = 0.0;
        for tid in 0..mesh.triangles.len() {
            if !mesh.triangle_valid[tid] {
                continue;
            }
            let tri = mesh.triangles[tid];
            let a = mesh.get_vertex(tri.a);
            let b = mesh.get_vertex(tri.b);
            let c = mesh.get_vertex(tri.c);
            vol6 += FMathd::dot3(a, FMathd::cross3(b, c));
            area += FMathd::triangle_area(a, b, c);
        }
        (vol6 / 6.0, area)
    }
}
