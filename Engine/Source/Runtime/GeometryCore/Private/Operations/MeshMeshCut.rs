use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_edits::FDynamicMeshEdits;
use crate::index_util::FIndex3i;
use crate::math_util::FMathd;

/// Segment of intersection between two triangles `(tid_a, tid_b)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FMeshIntersectionSegment {
    pub tri_a: i32,
    pub tri_b: i32,
    pub point0: [f64; 3],
    pub point1: [f64; 3],
}

/// Pairwise mesh-mesh intersection cutter matching UE 6 FMeshMeshCut.
#[derive(Debug, Default, Clone)]
pub struct FMeshMeshCut {
    pub snap_tolerance: f64,
    pub track_inserted_vertices: bool,
    pub segments: Vec<FMeshIntersectionSegment>,
    pub inserted_vertices: Vec<i32>,
}

impl FMeshMeshCut {
    /// Find all intersecting triangle-triangle segments between `mesh_a` and `mesh_b`.
    pub fn find_intersections(&mut self, mesh_a: &FDynamicMesh3, mesh_b: &FDynamicMesh3) -> usize {
        self.segments.clear();
        let tol = self.snap_tolerance.max(1.0e-7);
        for ta in 0..mesh_a.max_triangle_id() {
            if !mesh_a.is_triangle(ta) {
                continue;
            }
            let tri_a = mesh_a.get_triangle(ta);
            let va = [
                mesh_a.get_vertex(tri_a.a),
                mesh_a.get_vertex(tri_a.b),
                mesh_a.get_vertex(tri_a.c),
            ];
            for tb in 0..mesh_b.max_triangle_id() {
                if !mesh_b.is_triangle(tb) {
                    continue;
                }
                let tri_b = mesh_b.get_triangle(tb);
                let vb = [
                    mesh_b.get_vertex(tri_b.a),
                    mesh_b.get_vertex(tri_b.b),
                    mesh_b.get_vertex(tri_b.c),
                ];
                if let Some((p0, p1)) = tri_tri_segment_intersection(va, vb, tol) {
                    self.segments.push(FMeshIntersectionSegment {
                        tri_a: ta,
                        tri_b: tb,
                        point0: p0,
                        point1: p1,
                    });
                }
            }
        }
        self.segments.len()
    }

    /// Split triangles of `mesh_a` along recorded intersection segments by poking at midpoints.
    pub fn cut(&mut self, mesh_a: &mut FDynamicMesh3) -> usize {
        self.inserted_vertices.clear();
        let mut cut_count = 0usize;
        let segs = self.segments.clone();
        for seg in segs {
            if !mesh_a.is_triangle(seg.tri_a) {
                continue;
            }
            let mid = FMathd::lerp3(seg.point0, seg.point1, 0.5);
            let tri = mesh_a.get_triangle(seg.tri_a);
            let bary = barycentric_clamped(
                mid,
                mesh_a.get_vertex(tri.a),
                mesh_a.get_vertex(tri.b),
                mesh_a.get_vertex(tri.c),
            );
            if let Some(info) = FDynamicMeshEdits::poke_triangle(mesh_a, seg.tri_a, bary) {
                if self.track_inserted_vertices {
                    self.inserted_vertices.push(info.new_vertex);
                }
                cut_count += 1;
            }
        }
        cut_count
    }
}

/// Self-intersection cutter operating on a single mesh matching UE 6 FMeshSelfCut.
#[derive(Debug, Default, Clone)]
pub struct FMeshSelfCut {
    pub snap_tolerance: f64,
    pub track_inserted_vertices: bool,
    pub vertex_chains: Vec<i32>,
    pub segments: Vec<FMeshIntersectionSegment>,
}

impl FMeshSelfCut {
    /// Detect non-adjacent self-intersecting triangle pairs inside `mesh`.
    pub fn find_self_intersections(&mut self, mesh: &FDynamicMesh3) -> usize {
        self.segments.clear();
        let tol = self.snap_tolerance.max(1.0e-7);
        let max_t = mesh.max_triangle_id();
        for ta in 0..max_t {
            if !mesh.is_triangle(ta) {
                continue;
            }
            let tri_a = mesh.get_triangle(ta);
            let va = [
                mesh.get_vertex(tri_a.a),
                mesh.get_vertex(tri_a.b),
                mesh.get_vertex(tri_a.c),
            ];
            for tb in (ta + 1)..max_t {
                if !mesh.is_triangle(tb) {
                    continue;
                }
                let tri_b = mesh.get_triangle(tb);
                if triangles_share_vertex(tri_a, tri_b) {
                    continue;
                }
                let vb = [
                    mesh.get_vertex(tri_b.a),
                    mesh.get_vertex(tri_b.b),
                    mesh.get_vertex(tri_b.c),
                ];
                if let Some((p0, p1)) = tri_tri_segment_intersection(va, vb, tol) {
                    self.segments.push(FMeshIntersectionSegment {
                        tri_a: ta,
                        tri_b: tb,
                        point0: p0,
                        point1: p1,
                    });
                }
            }
        }
        self.segments.len()
    }
}

/// Return true when two triangles share at least one vertex index.
fn triangles_share_vertex(a: FIndex3i, b: FIndex3i) -> bool {
    b.contains(a.a) || b.contains(a.b) || b.contains(a.c)
}

/// Compute the intersection segment between two non-coplanar 3D triangles, if any.
pub(crate) fn tri_tri_segment_intersection(
    va: [[f64; 3]; 3],
    vb: [[f64; 3]; 3],
    tol: f64,
) -> Option<([f64; 3], [f64; 3])> {
    let na = FMathd::triangle_normal(va[0], va[1], va[2]);
    let da = FMathd::dot3(na, va[0]);
    let dist_b = [
        FMathd::dot3(na, vb[0]) - da,
        FMathd::dot3(na, vb[1]) - da,
        FMathd::dot3(na, vb[2]) - da,
    ];
    if dist_b.iter().all(|&d| d > tol) || dist_b.iter().all(|&d| d < -tol) {
        return None;
    }
    let nb = FMathd::triangle_normal(vb[0], vb[1], vb[2]);
    let db = FMathd::dot3(nb, vb[0]);
    let dist_a = [
        FMathd::dot3(nb, va[0]) - db,
        FMathd::dot3(nb, va[1]) - db,
        FMathd::dot3(nb, va[2]) - db,
    ];
    if dist_a.iter().all(|&d| d > tol) || dist_a.iter().all(|&d| d < -tol) {
        return None;
    }
    let dir = FMathd::cross3(na, nb);
    if FMathd::dot3(dir, dir) <= tol * tol {
        return None;
    }
    let unit_dir = FMathd::normalized3(dir);
    let ia = plane_crossing_interval(va, dist_a, unit_dir)?;
    let ib = plane_crossing_interval(vb, dist_b, unit_dir)?;
    let lo = ia.0.max(ib.0);
    let hi = ia.1.min(ib.1);
    if lo > hi + tol {
        return None;
    }
    let p0 = if ia.0 >= ib.0 { ia.2 } else { ib.2 };
    let p1 = if ia.1 <= ib.1 { ia.3 } else { ib.3 };
    Some((p0, p1))
}

/// Compute the projected 1D interval `(t_min, t_max, pt_min, pt_max)` where triangle `v` crosses a plane.
fn plane_crossing_interval(
    v: [[f64; 3]; 3],
    d: [f64; 3],
    axis: [f64; 3],
) -> Option<(f64, f64, [f64; 3], [f64; 3])> {
    let mut pts = Vec::new();
    for i in 0..3 {
        let j = (i + 1) % 3;
        let di = d[i];
        let dj = d[j];
        if di.abs() <= 1.0e-12 {
            pts.push(v[i]);
        } else if (di > 0.0 && dj < 0.0) || (di < 0.0 && dj > 0.0) {
            let t = di / (di - dj);
            pts.push(FMathd::lerp3(v[i], v[j], t));
        }
    }
    if pts.len() < 2 {
        return None;
    }
    let mut best_min = (f64::INFINITY, pts[0]);
    let mut best_max = (f64::NEG_INFINITY, pts[0]);
    for p in pts {
        let proj = FMathd::dot3(p, axis);
        if proj < best_min.0 {
            best_min = (proj, p);
        }
        if proj > best_max.0 {
            best_max = (proj, p);
        }
    }
    Some((best_min.0, best_max.0, best_min.1, best_max.1))
}

/// Compute clamped interior barycentric coordinates of `p` relative to triangle `(a, b, c)`.
fn barycentric_clamped(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let v0 = FMathd::sub3(b, a);
    let v1 = FMathd::sub3(c, a);
    let v2 = FMathd::sub3(p, a);
    let d00 = FMathd::dot3(v0, v0);
    let d01 = FMathd::dot3(v0, v1);
    let d11 = FMathd::dot3(v1, v1);
    let d20 = FMathd::dot3(v2, v0);
    let d21 = FMathd::dot3(v2, v1);
    let denom = d00 * d11 - d01 * d01;
    if denom.abs() <= 1.0e-12 {
        return [1.0 / 3.0; 3];
    }
    let v = ((d11 * d20 - d01 * d21) / denom).clamp(0.05, 0.85);
    let w = ((d00 * d21 - d01 * d20) / denom).clamp(0.05, (0.95 - v).max(0.05));
    let u = (1.0 - v - w).max(0.05);
    let sum = u + v + w;
    [u / sum, v / sum, w / sum]
}
