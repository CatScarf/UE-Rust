use crate::dynamic_mesh_overlay::FDynamicMeshNormalOverlay;
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_queries::FDynamicMeshQueries;
use crate::index_util::INVALID_ID;
use crate::math_util::FMathd;
use std::collections::BTreeSet;

/// Strategy for combining split overlay normals into per-vertex normals matching UE 6 ECombineSplitNormalsMethod.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ECombineSplitNormalsMethod {
    #[default]
    Average,
    CopyAny,
}

/// Vertex, triangle, and overlay normal computation utility matching UE 6 FMeshNormals.
#[derive(Debug, Default, Clone)]
pub struct FMeshNormals {
    pub normals: Vec<[f64; 3]>,
}

impl FMeshNormals {
    /// Ensure buffer holds at least `count` entries, optionally zero-clearing.
    pub fn set_count(&mut self, count: usize, clear_to_zero: bool) {
        if self.normals.len() < count {
            self.normals.resize(count, [0.0; 3]);
        }
        if clear_to_zero {
            for n in self.normals.iter_mut().take(count) {
                *n = [0.0; 3];
            }
        }
    }

    /// Compute area-weighted face-averaged vertex normals for `mesh`.
    pub fn compute_vertex_normals(&mut self, mesh: &FDynamicMesh3) {
        self.compute_face_avg(mesh, true, false);
    }

    /// Compute vertex normals with configurable area and corner-angle weighting matching UE 6 Compute_FaceAvg.
    pub fn compute_face_avg(
        &mut self,
        mesh: &FDynamicMesh3,
        weight_by_area: bool,
        weight_by_angle: bool,
    ) {
        let max_v = mesh.max_vertex_id().max(0) as usize;
        self.set_count(max_v, true);
        for tid in 0..mesh.max_triangle_id() {
            if !mesh.is_triangle(tid) {
                continue;
            }
            let tri = mesh.get_triangle(tid);
            let a = mesh.get_vertex(tri.a);
            let b = mesh.get_vertex(tri.b);
            let c = mesh.get_vertex(tri.c);
            let n = FMathd::triangle_normal(a, b, c);
            let area = if weight_by_area {
                FMathd::triangle_area(a, b, c)
            } else {
                1.0
            };
            let weights = if weight_by_angle {
                let angles = triangle_corner_angles(a, b, c);
                [angles[0] * area, angles[1] * area, angles[2] * area]
            } else {
                [area, area, area]
            };
            for (vid, w) in [
                (tri.a, weights[0]),
                (tri.b, weights[1]),
                (tri.c, weights[2]),
            ] {
                let acc = &mut self.normals[vid as usize];
                acc[0] += n[0] * w;
                acc[1] += n[1] * w;
                acc[2] += n[2] * w;
            }
        }
        for vid in 0..mesh.max_vertex_id() {
            if mesh.is_vertex(vid) {
                self.normals[vid as usize] = FMathd::normalized3(self.normals[vid as usize]);
            }
        }
    }

    /// Compute per-triangle flat unit normals indexed by triangle ID.
    pub fn compute_triangle_normals(&mut self, mesh: &FDynamicMesh3) {
        let max_t = mesh.max_triangle_id().max(0) as usize;
        self.set_count(max_t, true);
        for tid in 0..mesh.max_triangle_id() {
            if mesh.is_triangle(tid) {
                self.normals[tid as usize] = FDynamicMeshQueries::get_tri_normal(mesh, tid);
            }
        }
    }

    /// Replace zero-length degenerate triangle normals with the nearest valid neighbor normal across the longest shared edge.
    pub fn set_degenerate_triangle_normals_to_neighbor_normal(&mut self, mesh: &FDynamicMesh3) {
        let max_t = mesh.max_triangle_id().max(0) as usize;
        if self.normals.len() < max_t {
            return;
        }
        for tid in 0..mesh.max_triangle_id() {
            if !mesh.is_triangle(tid) || !is_zero_vec(self.normals[tid as usize]) {
                continue;
            }
            let mut walked = BTreeSet::new();
            let mut stack = vec![tid];
            let mut found = None;
            while let Some(cur) = stack.pop() {
                if !walked.insert(cur) {
                    continue;
                }
                if !is_zero_vec(self.normals[cur as usize]) {
                    found = Some(self.normals[cur as usize]);
                    break;
                }
                let edges = mesh.get_tri_edges(cur);
                let mut neighbors = [(INVALID_ID, 0.0f64); 3];
                for (i, slot) in neighbors.iter_mut().enumerate() {
                    let eid = edges.get(i);
                    if !mesh.is_edge(eid) {
                        continue;
                    }
                    let e = mesh.edges[eid as usize];
                    let other = if e.tri.a == cur { e.tri.b } else { e.tri.a };
                    if other != INVALID_ID {
                        let d = FMathd::sub3(mesh.get_vertex(e.vert.a), mesh.get_vertex(e.vert.b));
                        *slot = (other, FMathd::dot3(d, d));
                    }
                }
                neighbors.sort_by(|a, b| a.1.total_cmp(&b.1));
                for &(other, _) in &neighbors {
                    if other != INVALID_ID && !walked.contains(&other) {
                        stack.push(other);
                    }
                }
            }
            if let Some(valid_n) = found {
                for &w in &walked {
                    if is_zero_vec(self.normals[w as usize]) {
                        self.normals[w as usize] = valid_n;
                    }
                }
            }
        }
    }

    /// Copy computed vertex normals onto `mesh.vertex_normals`, optionally inverting.
    pub fn copy_to_vertex_normals(&self, mesh: &mut FDynamicMesh3, invert: bool) {
        mesh.enable_vertex_normals([1.0, 0.0, 0.0]);
        let sign = if invert { -1.0f32 } else { 1.0f32 };
        let limit = self.normals.len().min(mesh.vertices.len());
        if let Some(dst) = &mut mesh.vertex_normals {
            for vi in 0..limit {
                if mesh.vertex_valid[vi] {
                    let n = self.normals[vi];
                    dst[vi] = [sign * n[0] as f32, sign * n[1] as f32, sign * n[2] as f32];
                }
            }
        }
    }

    /// Copy computed element normals onto `overlay`, optionally inverting.
    pub fn copy_to_overlay(&self, overlay: &mut FDynamicMeshNormalOverlay, invert: bool) {
        let sign = if invert { -1.0f32 } else { 1.0f32 };
        let limit = self.normals.len().min(overlay.elements.len());
        for eid in 0..limit {
            if overlay.element_valid[eid] {
                let n = self.normals[eid];
                overlay.elements[eid] =
                    [sign * n[0] as f32, sign * n[1] as f32, sign * n[2] as f32];
            }
        }
    }

    /// Populate per-vertex normals by combining split normals from `normal_overlay`.
    pub fn get_vertex_normals_from_overlay(
        &mut self,
        mesh: &FDynamicMesh3,
        normal_overlay: Option<&FDynamicMeshNormalOverlay>,
        method: ECombineSplitNormalsMethod,
    ) {
        let max_v = mesh.max_vertex_id().max(0) as usize;
        let Some(overlay) = normal_overlay else {
            self.normals = vec![[0.0, 0.0, 1.0]; max_v];
            return;
        };
        let init = match method {
            ECombineSplitNormalsMethod::Average => [0.0, 0.0, 0.0],
            ECombineSplitNormalsMethod::CopyAny => [0.0, 0.0, 1.0],
        };
        self.normals = vec![init; max_v];
        for tid in 0..mesh.max_triangle_id() {
            if !mesh.is_triangle(tid) || !overlay.is_set_triangle(tid) {
                continue;
            }
            let tri = mesh.get_triangle(tid);
            let et = overlay.get_triangle(tid);
            for (v, e) in [(tri.a, et.a), (tri.b, et.b), (tri.c, et.c)] {
                if let Some(n) = overlay.get_element(e) {
                    let n64 = [n[0] as f64, n[1] as f64, n[2] as f64];
                    match method {
                        ECombineSplitNormalsMethod::Average => {
                            let acc = &mut self.normals[v as usize];
                            acc[0] += n64[0];
                            acc[1] += n64[1];
                            acc[2] += n64[2];
                        }
                        ECombineSplitNormalsMethod::CopyAny => {
                            self.normals[v as usize] = n64;
                        }
                    }
                }
            }
        }
        if method == ECombineSplitNormalsMethod::Average {
            for n in &mut self.normals {
                *n = FMathd::normalized3(*n);
            }
        }
    }

    /// Convenience helper computing area-weighted vertex normals directly onto `mesh`.
    pub fn quick_compute_vertex_normals(mesh: &mut FDynamicMesh3, invert: bool) {
        let mut calc = Self::default();
        calc.compute_vertex_normals(mesh);
        calc.copy_to_vertex_normals(mesh, invert);
    }
}

/// Return true when all three components of `v` are zero.
fn is_zero_vec(v: [f64; 3]) -> bool {
    v[0] == 0.0 && v[1] == 0.0 && v[2] == 0.0
}

/// Compute interior opening angles (in radians) at the three corners of triangle `(a, b, c)`.
fn triangle_corner_angles(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let ab = FMathd::normalized3(FMathd::sub3(b, a));
    let ac = FMathd::normalized3(FMathd::sub3(c, a));
    let ba = [-ab[0], -ab[1], -ab[2]];
    let bc = FMathd::normalized3(FMathd::sub3(c, b));
    let ca = [-ac[0], -ac[1], -ac[2]];
    let cb = [-bc[0], -bc[1], -bc[2]];
    [
        FMathd::dot3(ab, ac).clamp(-1.0, 1.0).acos(),
        FMathd::dot3(ba, bc).clamp(-1.0, 1.0).acos(),
        FMathd::dot3(ca, cb).clamp(-1.0, 1.0).acos(),
    ]
}
