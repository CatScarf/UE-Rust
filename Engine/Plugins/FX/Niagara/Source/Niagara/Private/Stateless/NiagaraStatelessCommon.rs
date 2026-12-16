use crate::compiled_data::FNiagaraVariableBase;
use ue_core::transform::{FQuat, FTransform};

/// Coordinate space enum matching `ENiagaraCoordinateSpace`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(usize)]
pub enum ENiagaraCoordinateSpace {
    #[default]
    Simulation = 0,
    World = 1,
    Local = 2,
}

/// Stateless feature mask bit for GPU execution matching `ENiagaraStatelessFeatureMask::ExecuteGPU`.
pub const STATELESS_FEATURE_EXECUTE_GPU: u32 = 1 << 0;
/// Stateless feature mask bit for CPU execution matching `ENiagaraStatelessFeatureMask::ExecuteCPU`.
pub const STATELESS_FEATURE_EXECUTE_CPU: u32 = 1 << 1;

const LOCAL_TO_WORLD_INDEX: i8 = 0;
const WORLD_TO_LOCAL_INDEX: i8 = 1;
const IDENTITY_INDEX: i8 = -1;

/// Space transform remap table matching UE `FNiagaraStatelessSpaceTransforms`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraStatelessSpaceTransforms {
    transform_remap: [[i8; 3]; 3],
    transforms: [FTransform; 2],
}

impl Default for FNiagaraStatelessSpaceTransforms {
    /// Construct identity space transforms.
    fn default() -> Self {
        Self {
            transform_remap: [[IDENTITY_INDEX; 3]; 3],
            transforms: [FTransform::identity(), FTransform::identity()],
        }
    }
}

impl FNiagaraStatelessSpaceTransforms {
    /// Populate the 3x3 space remap table and cached transforms matching `InitializeTransforms`.
    pub fn initialize_transforms(&mut self, is_local_space: bool, local_to_world: FTransform) {
        let local = ENiagaraCoordinateSpace::Local as usize;
        let world = ENiagaraCoordinateSpace::World as usize;
        let sim = ENiagaraCoordinateSpace::Simulation as usize;

        self.transform_remap[local][local] = IDENTITY_INDEX;
        self.transform_remap[local][world] = LOCAL_TO_WORLD_INDEX;
        self.transform_remap[local][sim] = if is_local_space {
            IDENTITY_INDEX
        } else {
            LOCAL_TO_WORLD_INDEX
        };

        self.transform_remap[world][local] = WORLD_TO_LOCAL_INDEX;
        self.transform_remap[world][world] = IDENTITY_INDEX;
        self.transform_remap[world][sim] = if is_local_space {
            WORLD_TO_LOCAL_INDEX
        } else {
            IDENTITY_INDEX
        };

        self.transform_remap[sim][local] = if is_local_space {
            IDENTITY_INDEX
        } else {
            WORLD_TO_LOCAL_INDEX
        };
        self.transform_remap[sim][world] = if is_local_space {
            LOCAL_TO_WORLD_INDEX
        } else {
            IDENTITY_INDEX
        };
        self.transform_remap[sim][sim] = IDENTITY_INDEX;

        self.transforms[LOCAL_TO_WORLD_INDEX as usize] = local_to_world;
        self.transforms[WORLD_TO_LOCAL_INDEX as usize] = invert_transform(local_to_world);
    }

    /// Update cached transforms if `local_to_world` changed matching `UpdateTransforms`.
    pub fn update_transforms(&mut self, local_to_world: FTransform) -> bool {
        if transforms_equal(
            local_to_world,
            self.transforms[LOCAL_TO_WORLD_INDEX as usize],
        ) {
            return false;
        }
        self.transforms[LOCAL_TO_WORLD_INDEX as usize] = local_to_world;
        self.transforms[WORLD_TO_LOCAL_INDEX as usize] = invert_transform(local_to_world);
        true
    }

    /// Look up the transform between `src` and `dst` spaces matching `GetTransform`.
    pub fn get_transform(
        &self,
        src: ENiagaraCoordinateSpace,
        dst: ENiagaraCoordinateSpace,
    ) -> FTransform {
        let idx = self.transform_remap[src as usize][dst as usize];
        if idx == IDENTITY_INDEX {
            FTransform::identity()
        } else {
            self.transforms[idx as usize]
        }
    }

    /// Transform a 3D position between spaces matching `TransformPosition`.
    pub fn transform_position(
        &self,
        src: ENiagaraCoordinateSpace,
        dst: ENiagaraCoordinateSpace,
        position: [f32; 3],
    ) -> [f32; 3] {
        let idx = self.transform_remap[src as usize][dst as usize];
        if idx == IDENTITY_INDEX {
            position
        } else {
            apply_transform_position(self.transforms[idx as usize], position)
        }
    }

    /// Transform a 3D vector with scale between spaces matching `TransformVector`.
    pub fn transform_vector(
        &self,
        src: ENiagaraCoordinateSpace,
        dst: ENiagaraCoordinateSpace,
        vector: [f32; 3],
    ) -> [f32; 3] {
        let idx = self.transform_remap[src as usize][dst as usize];
        if idx == IDENTITY_INDEX {
            vector
        } else {
            let t = self.transforms[idx as usize];
            rotate_vec(
                t.rotation,
                [
                    vector[0] * t.scale[0] as f32,
                    vector[1] * t.scale[1] as f32,
                    vector[2] * t.scale[2] as f32,
                ],
            )
        }
    }

    /// Transform a 3D direction without scale between spaces matching `TransformVectorNoScale`.
    pub fn transform_vector_no_scale(
        &self,
        src: ENiagaraCoordinateSpace,
        dst: ENiagaraCoordinateSpace,
        vector: [f32; 3],
    ) -> [f32; 3] {
        let idx = self.transform_remap[src as usize][dst as usize];
        if idx == IDENTITY_INDEX {
            vector
        } else {
            rotate_vec(self.transforms[idx as usize].rotation, vector)
        }
    }

    /// Transform a quaternion rotation between spaces matching `TransformRotation`.
    pub fn transform_rotation(
        &self,
        src: ENiagaraCoordinateSpace,
        dst: ENiagaraCoordinateSpace,
        rotation: FQuat,
    ) -> FQuat {
        let idx = self.transform_remap[src as usize][dst as usize];
        if idx == IDENTITY_INDEX {
            rotation
        } else {
            quat_mul(self.transforms[idx as usize].rotation, rotation)
        }
    }
}

/// Global stateless feature flags and standard variable table matching `FNiagaraStatelessGlobals`.
#[derive(Clone, Debug)]
pub struct FNiagaraStatelessGlobals {
    pub feature_mask: u32,
    pub pending_feature_mask: Option<u32>,
    pub current_variables: Vec<FNiagaraVariableBase>,
    pub previous_variables: Vec<FNiagaraVariableBase>,
}

impl Default for FNiagaraStatelessGlobals {
    /// Populate the 19 current and 10 previous canonical stateless variables matching `NiagaraStatelessCommon::Initialize`.
    fn default() -> Self {
        let mk = |name: &str, ty: &str| FNiagaraVariableBase {
            name: name.to_string(),
            type_name: ty.to_string(),
            ..Default::default()
        };
        Self {
            feature_mask: STATELESS_FEATURE_EXECUTE_GPU | STATELESS_FEATURE_EXECUTE_CPU,
            pending_feature_mask: None,
            current_variables: vec![
                mk("CameraOffset", "Float"),
                mk("Color", "Color"),
                mk("DynamicMaterialParameter", "Vec4"),
                mk("DynamicMaterialParameter1", "Vec4"),
                mk("DynamicMaterialParameter2", "Vec4"),
                mk("DynamicMaterialParameter3", "Vec4"),
                mk("MaterialRandom", "Float"),
                mk("MeshIndex", "Int"),
                mk("MeshOrientation", "Quat"),
                mk("Position", "Position"),
                mk("RibbonWidth", "Float"),
                mk("Scale", "Vec3"),
                mk("SpriteAlignment", "Vec3"),
                mk("SpriteFacing", "Vec3"),
                mk("SpriteSize", "Vec2"),
                mk("SpriteRotation", "Float"),
                mk("SubImageIndex", "Float"),
                mk("UniqueID", "Int"),
                mk("Velocity", "Vec3"),
            ],
            previous_variables: vec![
                mk("Previous.CameraOffset", "Float"),
                mk("Previous.MeshOrientation", "Quat"),
                mk("Previous.Position", "Position"),
                mk("Previous.RibbonWidth", "Float"),
                mk("Previous.Scale", "Vec3"),
                mk("Previous.SpriteAlignment", "Vec3"),
                mk("Previous.SpriteFacing", "Vec3"),
                mk("Previous.SpriteSize", "Vec2"),
                mk("Previous.SpriteRotation", "Float"),
                mk("Previous.Velocity", "Vec3"),
            ],
        }
    }
}

impl FNiagaraStatelessGlobals {
    /// Stage a feature mask CVar toggle matching `SetUpdateFeatureMask`.
    pub fn set_update_feature_mask(&mut self, mask: u32, enabled: bool) {
        let mut next = self.pending_feature_mask.unwrap_or(self.feature_mask);
        if enabled {
            next |= mask;
        } else {
            next &= !mask;
        }
        self.pending_feature_mask = Some(next);
    }

    /// Commit any pending feature mask change and return true if scalability must refresh (`UpdateSettings`).
    pub fn update_settings(&mut self) -> bool {
        let Some(next) = self.pending_feature_mask.take() else {
            return false;
        };
        if next != self.feature_mask {
            self.feature_mask = next;
            true
        } else {
            false
        }
    }
}

/// Strip the `"Particles."` root namespace matching `NiagaraStatelessCommon::ConvertParticleVariableToStateless`.
pub fn convert_particle_variable_to_stateless(var: &FNiagaraVariableBase) -> FNiagaraVariableBase {
    let mut out = var.clone();
    if let Some(stripped) = out.name.strip_prefix("Particles.") {
        out.name = stripped.to_string();
    }
    out
}

/// Compare two transforms component-wise within small tolerance.
fn transforms_equal(a: FTransform, b: FTransform) -> bool {
    a.translation
        .iter()
        .zip(&b.translation)
        .all(|(x, y)| (x - y).abs() <= 1.0e-6)
        && a.scale
            .iter()
            .zip(&b.scale)
            .all(|(x, y)| (x - y).abs() <= 1.0e-6)
        && a.rotation
            .0
            .iter()
            .zip(&b.rotation.0)
            .all(|(x, y)| (x - y).abs() <= 1.0e-6)
}

/// Invert an `FTransform` (rotation + non-zero scale + translation).
fn invert_transform(t: FTransform) -> FTransform {
    let inv_q = FQuat([
        -t.rotation.0[0],
        -t.rotation.0[1],
        -t.rotation.0[2],
        t.rotation.0[3],
    ]);
    let inv_s = [
        if t.scale[0].abs() > 1.0e-8 {
            1.0 / t.scale[0]
        } else {
            0.0
        },
        if t.scale[1].abs() > 1.0e-8 {
            1.0 / t.scale[1]
        } else {
            0.0
        },
        if t.scale[2].abs() > 1.0e-8 {
            1.0 / t.scale[2]
        } else {
            0.0
        },
    ];
    let neg_t = [
        -t.translation[0] as f32,
        -t.translation[1] as f32,
        -t.translation[2] as f32,
    ];
    let rot_neg = rotate_vec(inv_q, neg_t);
    FTransform {
        rotation: inv_q,
        translation: [
            f64::from(rot_neg[0]) * inv_s[0],
            f64::from(rot_neg[1]) * inv_s[1],
            f64::from(rot_neg[2]) * inv_s[2],
        ],
        scale: inv_s,
    }
}

/// Apply scale, rotation, and translation to a 3D point.
fn apply_transform_position(t: FTransform, p: [f32; 3]) -> [f32; 3] {
    let scaled = [
        p[0] * t.scale[0] as f32,
        p[1] * t.scale[1] as f32,
        p[2] * t.scale[2] as f32,
    ];
    let r = rotate_vec(t.rotation, scaled);
    [
        r[0] + t.translation[0] as f32,
        r[1] + t.translation[1] as f32,
        r[2] + t.translation[2] as f32,
    ]
}

/// Rotate a 3D vector by a unit quaternion `(x, y, z, w)`.
fn rotate_vec(q: FQuat, v: [f32; 3]) -> [f32; 3] {
    let (qx, qy, qz, qw) = (q.0[0] as f32, q.0[1] as f32, q.0[2] as f32, q.0[3] as f32);
    let tx = 2.0 * (qy * v[2] - qz * v[1]);
    let ty = 2.0 * (qz * v[0] - qx * v[2]);
    let tz = 2.0 * (qx * v[1] - qy * v[0]);
    [
        v[0] + qw * tx + (qy * tz - qz * ty),
        v[1] + qw * ty + (qz * tx - qx * tz),
        v[2] + qw * tz + (qx * ty - qy * tx),
    ]
}

/// Multiply two quaternions `a * b` in `(x, y, z, w)` order.
fn quat_mul(a: FQuat, b: FQuat) -> FQuat {
    let (ax, ay, az, aw) = (a.0[0], a.0[1], a.0[2], a.0[3]);
    let (bx, by, bz, bw) = (b.0[0], b.0[1], b.0[2], b.0[3]);
    FQuat([
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ])
}
