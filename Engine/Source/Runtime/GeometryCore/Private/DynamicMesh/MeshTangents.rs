use crate::dynamic_mesh_attribute_set::FDynamicMeshAttributeSet;
use crate::dynamic_mesh_overlay::{FDynamicMeshNormalOverlay, FDynamicMeshUVOverlay};
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::math_util::FMathd;

/// Configuration for tangent-space calculation matching UE 6 FComputeTangentsOptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FComputeTangentsOptions {
    pub averaged: bool,
    pub split_by_is_mirrored: bool,
    pub angle_weighted: bool,
}

impl Default for FComputeTangentsOptions {
    /// Default options enable MikkT-style averaged, mirrored-split, angle-weighted tangents.
    fn default() -> Self {
        Self {
            averaged: true,
            split_by_is_mirrored: true,
            angle_weighted: true,
        }
    }
}

/// Read-only accessor for mesh tangent frames matching UE 6 FDynamicMeshTangents.
pub struct FDynamicMeshTangents<'a> {
    pub mesh: &'a FDynamicMesh3,
    pub attributes: Option<&'a FDynamicMeshAttributeSet>,
}

impl<'a> FDynamicMeshTangents<'a> {
    /// Bind tangent queries to `mesh` and optional `attributes`.
    pub fn new(mesh: &'a FDynamicMesh3, attributes: Option<&'a FDynamicMeshAttributeSet>) -> Self {
        Self { mesh, attributes }
    }

    /// Return true when primary tangent and bitangent layers exist and optionally contain finite non-zero vectors.
    pub fn has_valid_tangents(&self, check_values: bool) -> bool {
        let Some(attrs) = self.attributes else {
            return false;
        };
        if !attrs.has_tangent_space() {
            return false;
        }
        if !check_values {
            return true;
        }
        let tangents = &attrs.normal_layers[1];
        let bitangents = &attrs.normal_layers[2];
        for tid in 0..self.mesh.max_triangle_id() {
            if !self.mesh.is_triangle(tid) {
                continue;
            }
            if !tangents.is_set_triangle(tid) || !bitangents.is_set_triangle(tid) {
                return false;
            }
            let tt = tangents.get_triangle(tid);
            let bt = bitangents.get_triangle(tid);
            for (te, be) in [(tt.a, bt.a), (tt.b, bt.b), (tt.c, bt.c)] {
                let (Some(t), Some(b)) = (tangents.get_element(te), bitangents.get_element(be))
                else {
                    return false;
                };
                if is_nearly_zero_or_nan(t) || is_nearly_zero_or_nan(b) {
                    return false;
                }
            }
        }
        true
    }

    /// Fetch `(normal, tangent, bitangent)` at triangle `tid`, corner `corner_idx` (`0..=2`).
    pub fn get_tangent_frame(&self, tid: i32, corner_idx: usize) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let Some(attrs) = self.attributes else {
            return ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        };
        let Some(normals) = attrs.primary_normals() else {
            return ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        };
        if !normals.is_set_triangle(tid) {
            return ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        }
        let n = normals
            .get_element(normals.get_triangle(tid).get(corner_idx))
            .unwrap_or([0.0, 0.0, 1.0]);
        if attrs.has_tangent_space()
            && attrs.normal_layers[1].is_set_triangle(tid)
            && attrs.normal_layers[2].is_set_triangle(tid)
        {
            let t = attrs.normal_layers[1]
                .get_element(attrs.normal_layers[1].get_triangle(tid).get(corner_idx))
                .unwrap_or([1.0, 0.0, 0.0]);
            let b = attrs.normal_layers[2]
                .get_element(attrs.normal_layers[2].get_triangle(tid).get(corner_idx))
                .unwrap_or([0.0, 1.0, 0.0]);
            return (n, t, b);
        }
        let (t, b) = make_perp_vectors(n);
        (n, t, b)
    }
}

/// Per-triangle or per-triangle-corner tangent calculator matching UE 6 TMeshTangents<double>.
#[derive(Debug, Default, Clone)]
pub struct FMeshTangentsd {
    pub tangents: Vec<[f64; 3]>,
    pub bitangents: Vec<[f64; 3]>,
    pub all_degenerate_tris: Vec<i32>,
}

impl FMeshTangentsd {
    /// Resize tangent and bitangent storage to at least `count` vectors.
    pub fn set_tangent_count(&mut self, count: usize, clear_to_zero: bool) {
        if self.tangents.len() < count {
            self.tangents.resize(count, [0.0; 3]);
        }
        if self.bitangents.len() < count {
            self.bitangents.resize(count, [0.0; 3]);
        }
        if clear_to_zero {
            for i in 0..count {
                self.tangents[i] = [0.0; 3];
                self.bitangents[i] = [0.0; 3];
            }
        }
    }

    /// Compute per-triangle tangents and bitangents from UV derivatives matching UE 6 ComputeTriangleTangents.
    pub fn compute_triangle_tangents(
        &mut self,
        mesh: &FDynamicMesh3,
        uv_overlay: &FDynamicMeshUVOverlay,
        orthogonalize: bool,
    ) {
        let max_t = mesh.max_triangle_id().max(0) as usize;
        self.set_tangent_count(max_t, true);
        self.all_degenerate_tris.clear();
        for tid in 0..mesh.max_triangle_id() {
            if !mesh.is_triangle(tid) {
                continue;
            }
            if !uv_overlay.is_set_triangle(tid) {
                self.all_degenerate_tris.push(tid);
                continue;
            }
            let tri = mesh.get_triangle(tid);
            let verts = [
                mesh.get_vertex(tri.a),
                mesh.get_vertex(tri.b),
                mesh.get_vertex(tri.c),
            ];
            let uv_tri = uv_overlay.get_triangle(tid);
            let uvs = [
                uv_overlay.get_element(uv_tri.a).unwrap_or([0.0, 0.0]),
                uv_overlay.get_element(uv_tri.b).unwrap_or([0.0, 0.0]),
                uv_overlay.get_element(uv_tri.c).unwrap_or([0.0, 0.0]),
            ];
            let (mut t, mut b, _sign, degen) = compute_face_tangent(verts, uvs);
            if degen {
                self.all_degenerate_tris.push(tid);
            }
            if orthogonalize {
                let n = FMathd::triangle_normal(verts[0], verts[1], verts[2]);
                t = gram_schmidt_ortho(t, n);
                let b_ortho = FMathd::cross3(n, t);
                let sign = if FMathd::dot3(b_ortho, b) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                b = FMathd::scale3(FMathd::normalized3(b_ortho), sign);
            }
            self.tangents[tid as usize] = t;
            self.bitangents[tid as usize] = b;
        }
    }

    /// Compute per-triangle-corner tangents (`3 * tid + corner`) matching UE 6 ComputeTriVertexTangents.
    pub fn compute_tri_vertex_tangents(
        &mut self,
        mesh: &FDynamicMesh3,
        normal_overlay: &FDynamicMeshNormalOverlay,
        uv_overlay: &FDynamicMeshUVOverlay,
        options: FComputeTangentsOptions,
    ) {
        let max_t = mesh.max_triangle_id().max(0) as usize;
        self.set_tangent_count(max_t * 3, true);
        self.all_degenerate_tris.clear();
        for tid in 0..mesh.max_triangle_id() {
            if !mesh.is_triangle(tid) || !uv_overlay.is_set_triangle(tid) {
                continue;
            }
            let tri = mesh.get_triangle(tid);
            let verts = [
                mesh.get_vertex(tri.a),
                mesh.get_vertex(tri.b),
                mesh.get_vertex(tri.c),
            ];
            let uv_tri = uv_overlay.get_triangle(tid);
            let uvs = [
                uv_overlay.get_element(uv_tri.a).unwrap_or([0.0, 0.0]),
                uv_overlay.get_element(uv_tri.b).unwrap_or([0.0, 0.0]),
                uv_overlay.get_element(uv_tri.c).unwrap_or([0.0, 0.0]),
            ];
            let (face_t, face_b, _sign, degen) = compute_face_tangent(verts, uvs);
            if degen {
                self.all_degenerate_tris.push(tid);
            }
            let norm_tri = normal_overlay.get_triangle(tid);
            let base = (tid as usize) * 3;
            for c in 0..3 {
                let n32 = normal_overlay
                    .get_element(norm_tri.get(c))
                    .unwrap_or([0.0, 0.0, 1.0]);
                let n = FMathd::normalized3([n32[0] as f64, n32[1] as f64, n32[2] as f64]);
                let t = gram_schmidt_ortho(face_t, n);
                let b_dir = FMathd::cross3(n, t);
                let sign = if options.split_by_is_mirrored && FMathd::dot3(b_dir, face_b) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                self.tangents[base + c] = t;
                self.bitangents[base + c] = FMathd::scale3(FMathd::normalized3(b_dir), sign);
            }
        }
    }
}

/// Compute face tangent, bitangent, handedness sign, and degeneracy flag from triangle vertices and UVs.
pub fn compute_face_tangent(
    verts: [[f64; 3]; 3],
    uvs: [[f32; 2]; 3],
) -> ([f64; 3], [f64; 3], f64, bool) {
    let uv1 = [
        (uvs[1][0] - uvs[0][0]) as f64,
        (uvs[1][1] - uvs[0][1]) as f64,
    ];
    let uv2 = [
        (uvs[2][0] - uvs[0][0]) as f64,
        (uvs[2][1] - uvs[0][1]) as f64,
    ];
    let e1 = FMathd::sub3(verts[1], verts[0]);
    let e2 = FMathd::sub3(verts[2], verts[0]);
    let tri_t = FMathd::sub3(FMathd::scale3(e1, uv2[1]), FMathd::scale3(e2, uv1[1]));
    let tri_b = FMathd::add3(FMathd::scale3(e1, -uv2[0]), FMathd::scale3(e2, uv1[0]));
    let raw_area = uv1[0] * uv2[1] - uv1[1] * uv2[0];
    let preserve = raw_area >= 0.0;
    let abs_area = raw_area.abs();
    let t_len = FMathd::dot3(tri_t, tri_t).sqrt();
    let b_len = FMathd::dot3(tri_b, tri_b).sqrt();
    let mut t_out = if t_len > 0.0 {
        FMathd::scale3(tri_t, 1.0 / t_len)
    } else {
        [0.0; 3]
    };
    let mut b_out = if b_len > 0.0 {
        FMathd::scale3(tri_b, 1.0 / b_len)
    } else {
        [0.0; 3]
    };
    let sign = if preserve {
        1.0
    } else {
        t_out = [-t_out[0], -t_out[1], -t_out[2]];
        b_out = [-b_out[0], -b_out[1], -b_out[2]];
        -1.0
    };
    (t_out, b_out, sign, abs_area < FMathd::ZERO_TOLERANCE)
}

/// Gram-Schmidt orthogonalize `vec` against unit normal `normal`.
fn gram_schmidt_ortho(vec: [f64; 3], normal: [f64; 3]) -> [f64; 3] {
    let proj = FMathd::dot3(vec, normal);
    FMathd::normalized3(FMathd::sub3(vec, FMathd::scale3(normal, proj)))
}

/// Return true when `v` has NaN components or squared length below `1e-12`.
fn is_nearly_zero_or_nan(v: [f32; 3]) -> bool {
    v.iter().any(|c| c.is_nan()) || (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) < 1e-12
}

/// Construct an orthonormal pair `(tangent, bitangent)` perpendicular to `normal`.
fn make_perp_vectors(normal: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let n = FMathd::normalized3([normal[0] as f64, normal[1] as f64, normal[2] as f64]);
    let up = if n[2].abs() < 0.99 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let t = FMathd::normalized3(FMathd::cross3(up, n));
    let b = FMathd::normalized3(FMathd::cross3(n, t));
    (
        [t[0] as f32, t[1] as f32, t[2] as f32],
        [b[0] as f32, b[1] as f32, b[2] as f32],
    )
}
