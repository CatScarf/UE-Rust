use crate::dynamic_mesh_attribute_set::FDynamicMeshAttributeSet;
use crate::dynamic_mesh3::FDynamicMesh3;
use crate::dynamic_mesh3_edits::FDynamicMeshEdits;
use crate::math_util::FMathd;

/// Bitmask controlling which mesh channels are transformed matching UE 6 MeshTransforms::ETransformAttributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ETransformAttributes(pub u8);

impl ETransformAttributes {
    pub const NONE: Self = Self(0);
    pub const POSITIONS: Self = Self(1 << 0);
    pub const VERTEX_NORMALS: Self = Self(1 << 1);
    pub const NORMALS: Self = Self(1 << 2);
    pub const TANGENTS: Self = Self(1 << 3);
    pub const SCULPT_LAYERS: Self = Self(1 << 4);
    pub const ALL: Self = Self(0x1F);

    /// Return true when all bits of `flag` are set.
    pub fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }
}

/// SRT rigid/scale transform matching UE 6 FTransformSRT3d for MeshTransforms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FTransformSRT3d {
    pub rotation: [f64; 4],
    pub translation: [f64; 3],
    pub scale: [f64; 3],
}

impl Default for FTransformSRT3d {
    /// Construct an identity SRT transform.
    fn default() -> Self {
        Self {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl FTransformSRT3d {
    /// Return the determinant sign product `scale.x * scale.y * scale.z`.
    pub fn get_determinant(&self) -> f64 {
        self.scale[0] * self.scale[1] * self.scale[2]
    }

    /// Transform a 3D point `p` by scale, rotation, then translation.
    pub fn transform_position(&self, p: [f64; 3]) -> [f64; 3] {
        let scaled = [
            p[0] * self.scale[0],
            p[1] * self.scale[1],
            p[2] * self.scale[2],
        ];
        let rot = quat_rotate(self.rotation, scaled);
        FMathd::add3(rot, self.translation)
    }

    /// Transform a 3D direction vector `v` by scale then rotation.
    pub fn transform_vector(&self, v: [f64; 3]) -> [f64; 3] {
        let scaled = [
            v[0] * self.scale[0],
            v[1] * self.scale[1],
            v[2] * self.scale[2],
        ];
        quat_rotate(self.rotation, scaled)
    }

    /// Transform a unit normal using safe inverse scale followed by rotation and renormalization.
    pub fn transform_normal(&self, n: [f64; 3]) -> [f64; 3] {
        let inv = [
            if self.scale[0].abs() > FMathd::ZERO_TOLERANCE {
                1.0 / self.scale[0]
            } else {
                0.0
            },
            if self.scale[1].abs() > FMathd::ZERO_TOLERANCE {
                1.0 / self.scale[1]
            } else {
                0.0
            },
            if self.scale[2].abs() > FMathd::ZERO_TOLERANCE {
                1.0 / self.scale[2]
            } else {
                0.0
            },
        ];
        let scaled = [n[0] * inv[0], n[1] * inv[1], n[2] * inv[2]];
        FMathd::normalized3(quat_rotate(self.rotation, scaled))
    }

    /// Apply the inverse SRT transform to a 3D point `p`.
    pub fn inverse_transform_position(&self, p: [f64; 3]) -> [f64; 3] {
        let inv_q = quat_conjugate(self.rotation);
        let unrot = quat_rotate(inv_q, FMathd::sub3(p, self.translation));
        [
            if self.scale[0].abs() > FMathd::ZERO_TOLERANCE {
                unrot[0] / self.scale[0]
            } else {
                0.0
            },
            if self.scale[1].abs() > FMathd::ZERO_TOLERANCE {
                unrot[1] / self.scale[1]
            } else {
                0.0
            },
            if self.scale[2].abs() > FMathd::ZERO_TOLERANCE {
                unrot[2] / self.scale[2]
            } else {
                0.0
            },
        ]
    }
}

/// Static mesh transformation operations matching UE 6 MeshTransforms namespace.
pub struct FMeshTransforms;

impl FMeshTransforms {
    /// Translate all live vertices of `mesh` by `translation`.
    pub fn translate(mesh: &mut FDynamicMesh3, translation: [f64; 3], attrs: ETransformAttributes) {
        if attrs.contains(ETransformAttributes::POSITIONS) {
            for vid in 0..mesh.max_vertex_id() {
                if mesh.is_vertex(vid) {
                    mesh.set_vertex(vid, FMathd::add3(mesh.get_vertex(vid), translation));
                }
            }
        }
    }

    /// Scale `mesh` around `origin`, updating normals/tangents and flipping orientation if determinant is negative.
    pub fn scale(
        mesh: &mut FDynamicMesh3,
        attributes: Option<&mut FDynamicMeshAttributeSet>,
        scale: [f64; 3],
        origin: [f64; 3],
        reverse_if_needed: bool,
        flags: ETransformAttributes,
    ) {
        let uniform = (scale[0] - scale[1]).abs() <= FMathd::ZERO_TOLERANCE
            && (scale[1] - scale[2]).abs() <= FMathd::ZERO_TOLERANCE;
        let inv_n = [
            if scale[0].abs() > FMathd::ZERO_TOLERANCE {
                (1.0 / scale[0]) as f32
            } else {
                scale[0] as f32
            },
            if scale[1].abs() > FMathd::ZERO_TOLERANCE {
                (1.0 / scale[1]) as f32
            } else {
                scale[1] as f32
            },
            if scale[2].abs() > FMathd::ZERO_TOLERANCE {
                (1.0 / scale[2]) as f32
            } else {
                scale[2] as f32
            },
        ];
        if flags.contains(ETransformAttributes::POSITIONS) {
            for vid in 0..mesh.max_vertex_id() {
                if mesh.is_vertex(vid) {
                    let p = mesh.get_vertex(vid);
                    mesh.set_vertex(
                        vid,
                        [
                            (p[0] - origin[0]) * scale[0] + origin[0],
                            (p[1] - origin[1]) * scale[1] + origin[1],
                            (p[2] - origin[2]) * scale[2] + origin[2],
                        ],
                    );
                }
            }
        }
        if !uniform
            && flags.contains(ETransformAttributes::VERTEX_NORMALS)
            && let Some(vnorms) = &mut mesh.vertex_normals
        {
            for (vid, n) in vnorms.iter_mut().enumerate() {
                if mesh.vertex_valid[vid] {
                    *n = normalize3_f32([n[0] * inv_n[0], n[1] * inv_n[1], n[2] * inv_n[2]]);
                }
            }
        }
        if !uniform && let Some(attr_set) = attributes {
            if flags.contains(ETransformAttributes::NORMALS)
                && let Some(norm_overlay) = attr_set.primary_normals_mut()
            {
                for (eid, n) in norm_overlay.elements.iter_mut().enumerate() {
                    if norm_overlay.element_valid[eid] {
                        *n = normalize3_f32([n[0] * inv_n[0], n[1] * inv_n[1], n[2] * inv_n[2]]);
                    }
                }
            }
            if flags.contains(ETransformAttributes::TANGENTS) && attr_set.has_tangent_space() {
                let ts = [scale[0] as f32, scale[1] as f32, scale[2] as f32];
                for layer in &mut attr_set.normal_layers[1..3] {
                    for (eid, t) in layer.elements.iter_mut().enumerate() {
                        if layer.element_valid[eid] {
                            *t = normalize3_f32([t[0] * ts[0], t[1] * ts[1], t[2] * ts[2]]);
                        }
                    }
                }
            }
        }
        if reverse_if_needed && scale[0] * scale[1] * scale[2] < 0.0 {
            FDynamicMeshEdits::reverse_orientation(mesh, false);
        }
    }

    /// Apply a full SRT transform to `mesh` and optional `attributes`.
    pub fn apply_transform(
        mesh: &mut FDynamicMesh3,
        attributes: Option<&mut FDynamicMeshAttributeSet>,
        transform: &FTransformSRT3d,
        reverse_if_needed: bool,
        flags: ETransformAttributes,
    ) {
        if flags.contains(ETransformAttributes::POSITIONS) {
            for vid in 0..mesh.max_vertex_id() {
                if mesh.is_vertex(vid) {
                    mesh.set_vertex(vid, transform.transform_position(mesh.get_vertex(vid)));
                }
            }
        }
        if flags.contains(ETransformAttributes::VERTEX_NORMALS)
            && let Some(vnorms) = &mut mesh.vertex_normals
        {
            for (vid, n) in vnorms.iter_mut().enumerate() {
                if mesh.vertex_valid[vid] {
                    let tn = transform.transform_normal([n[0] as f64, n[1] as f64, n[2] as f64]);
                    *n = [tn[0] as f32, tn[1] as f32, tn[2] as f32];
                }
            }
        }
        if let Some(attr_set) = attributes
            && flags.contains(ETransformAttributes::NORMALS)
            && let Some(norm_overlay) = attr_set.primary_normals_mut()
        {
            for (eid, n) in norm_overlay.elements.iter_mut().enumerate() {
                if norm_overlay.element_valid[eid] {
                    let tn = transform.transform_normal([n[0] as f64, n[1] as f64, n[2] as f64]);
                    *n = [tn[0] as f32, tn[1] as f32, tn[2] as f32];
                }
            }
        }
        if reverse_if_needed && transform.get_determinant() < 0.0 {
            FDynamicMeshEdits::reverse_orientation(mesh, false);
        }
    }

    /// Reverse mesh orientation whenever `transform` has a negative determinant.
    pub fn reverse_orientation_if_needed(mesh: &mut FDynamicMesh3, transform: &FTransformSRT3d) {
        if transform.get_determinant() < 0.0 {
            FDynamicMeshEdits::reverse_orientation(mesh, false);
        }
    }
}

/// Rotate 3D vector `v` by unit quaternion `q = [x, y, z, w]`.
fn quat_rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let qv = [q[0], q[1], q[2]];
    let t = FMathd::scale3(FMathd::cross3(qv, v), 2.0);
    FMathd::add3(
        v,
        FMathd::add3(FMathd::scale3(t, q[3]), FMathd::cross3(qv, t)),
    )
}

/// Return conjugate of quaternion `q = [x, y, z, w]`.
fn quat_conjugate(q: [f64; 4]) -> [f64; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

/// Normalize a 3D `f32` vector, returning `[0, 0, 1]` when degenerate.
fn normalize3_f32(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-8 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}
