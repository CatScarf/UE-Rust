use crate::containment_queries3::FHalfspace3d;
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::index_util::FIndex3i;
use crate::math_util::FMathd;

/// Cuts or clips an FDynamicMesh3 against a convex volume defined by halfspace planes matching UE 6 MeshConvexVolumeCut.cpp.
#[derive(Debug, Clone)]
pub struct FMeshConvexVolumeCut {
    pub planes: Vec<FHalfspace3d>,
    pub plane_tolerance: f64,
    pub keep_inside: bool,
}

impl Default for FMeshConvexVolumeCut {
    /// Construct a convex volume cutter keeping the negative (interior) side of each halfspace.
    fn default() -> Self {
        Self {
            planes: Vec::new(),
            plane_tolerance: 1.0e-6,
            keep_inside: true,
        }
    }
}

impl FMeshConvexVolumeCut {
    /// Clip `mesh` sequentially against all halfspaces in `self.planes` using Sutherland-Hodgman triangle clipping.
    pub fn cut(&self, mesh: &mut FDynamicMesh3) -> usize {
        let mut clipped_tris = 0usize;
        for plane in &self.planes {
            let mut work = Vec::new();
            for tid in 0..mesh.max_triangle_id() {
                if !mesh.is_triangle(tid) {
                    continue;
                }
                let tri = mesh.get_triangle(tid);
                let gid = mesh
                    .triangle_groups
                    .as_ref()
                    .and_then(|g| g.get(tid as usize).copied())
                    .unwrap_or(0);
                work.push((tid, tri, gid));
            }
            for (tid, tri, gid) in work {
                let pts = [
                    mesh.get_vertex(tri.a),
                    mesh.get_vertex(tri.b),
                    mesh.get_vertex(tri.c),
                ];
                let signed = [
                    signed_plane_dist(plane, pts[0], self.keep_inside),
                    signed_plane_dist(plane, pts[1], self.keep_inside),
                    signed_plane_dist(plane, pts[2], self.keep_inside),
                ];
                let all_in = signed.iter().all(|&d| d <= self.plane_tolerance);
                let all_out = signed.iter().all(|&d| d >= -self.plane_tolerance);
                if all_in {
                    continue;
                }
                mesh.remove_triangle(tid, false);
                clipped_tris += 1;
                if all_out {
                    continue;
                }
                let poly = clip_triangle_against_plane(pts, signed);
                if poly.len() >= 3 {
                    let vids: Vec<i32> = poly.iter().map(|&p| mesh.append_vertex(p)).collect();
                    for i in 1..(vids.len() - 1) {
                        mesh.append_triangle(FIndex3i::new(vids[0], vids[i], vids[i + 1]), gid);
                    }
                }
            }
        }
        clipped_tris
    }
}

/// Return signed distance where `<= 0` indicates the kept side of `plane`.
fn signed_plane_dist(plane: &FHalfspace3d, p: [f64; 3], keep_inside: bool) -> f64 {
    let raw = FMathd::dot3(plane.normal, p) - plane.constant;
    if keep_inside { raw } else { -raw }
}

/// Clip a 3-vertex polygon against `signed <= 0` returning the clipped 3D polygon vertices.
fn clip_triangle_against_plane(pts: [[f64; 3]; 3], d: [f64; 3]) -> Vec<[f64; 3]> {
    let mut out = Vec::with_capacity(4);
    for i in 0..3 {
        let j = (i + 1) % 3;
        let in_i = d[i] <= 0.0;
        let in_j = d[j] <= 0.0;
        if in_i {
            out.push(pts[i]);
        }
        if in_i != in_j {
            let denom = d[i] - d[j];
            let t = if denom.abs() > 1.0e-12 {
                (d[i] / denom).clamp(0.0, 1.0)
            } else {
                0.5
            };
            out.push(FMathd::lerp3(pts[i], pts[j], t));
        }
    }
    out
}
