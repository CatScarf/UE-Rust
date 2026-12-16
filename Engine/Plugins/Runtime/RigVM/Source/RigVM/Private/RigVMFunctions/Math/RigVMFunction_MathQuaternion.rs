use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_math_library as math_lib;
use crate::rig_vm_math_library::{ERigVMAxis, ERigVMEulerRotationOrder, FRigVMMathLibrary};
use std::f64::consts::{PI, TAU};
use ue_core::transform::{FQuat, FTransform};

/// Unreal rotator (Pitch, Yaw, Roll in degrees) matching UE 6 FRotator.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMRotator {
    pub pitch: f64,
    pub yaw: f64,
    pub roll: f64,
}

impl FRigVMRotator {
    /// Construct a rotator from (Pitch, Yaw, Roll) in degrees.
    pub fn new(pitch: f64, yaw: f64, roll: f64) -> Self {
        Self { pitch, yaw, roll }
    }

    /// Convert to unit quaternion matching UE 6 FRotator::Quaternion().
    pub fn to_quat(&self) -> FQuat {
        let deg_to_rad_half = PI / 360.0;
        let (sp, cp) = (self.pitch * deg_to_rad_half).sin_cos();
        let (sy, cy) = (self.yaw * deg_to_rad_half).sin_cos();
        let (sr, cr) = (self.roll * deg_to_rad_half).sin_cos();
        FQuat([
            cr * sp * sy - sr * cp * cy,
            -cr * sp * cy - sr * cp * sy,
            cr * cp * sy - sr * sp * cy,
            cr * cp * cy + sr * sp * sy,
        ])
    }

    /// Convert to Unreal Euler triple (X=Roll, Y=Pitch, Z=Yaw) matching FQuat::Euler().
    pub fn to_euler(&self) -> [f64; 3] {
        [self.roll, self.pitch, self.yaw]
    }
}

/// Construct a quaternion from Unreal Euler (Roll, Pitch, Yaw) degrees matching FQuat::MakeFromEuler.
pub fn quat_from_ue_euler(euler: [f64; 3]) -> FQuat {
    FRigVMRotator::new(euler[1], euler[2], euler[0]).to_quat()
}

/// Convert a unit quaternion into an Unreal FRotator (Pitch, Yaw, Roll in degrees).
pub fn quat_to_rotator(q: FQuat) -> FRigVMRotator {
    let [x, y, z, w] = math_lib::quat_normalize(q).0;
    let singularity = z * x - w * y;
    let yaw_y = 2.0 * (w * z + x * y);
    let yaw_x = 1.0 - 2.0 * (y * y + z * z);
    let yaw = yaw_y.atan2(yaw_x).to_degrees();
    if singularity < -0.499_999_5 {
        let roll = math_lib::unwind_degrees(-yaw - 2.0 * x.atan2(w).to_degrees());
        FRigVMRotator::new(-90.0, yaw, roll)
    } else if singularity > 0.499_999_5 {
        let roll = math_lib::unwind_degrees(yaw - 2.0 * x.atan2(w).to_degrees());
        FRigVMRotator::new(90.0, yaw, roll)
    } else {
        let pitch = (2.0 * singularity).clamp(-1.0, 1.0).asin().to_degrees();
        let roll = (-2.0 * (w * x + y * z))
            .atan2(1.0 - 2.0 * (x * x + y * y))
            .to_degrees();
        FRigVMRotator::new(pitch, yaw, roll)
    }
}

/// Convert a unit quaternion into Unreal Euler (Roll, Pitch, Yaw in degrees) matching FQuat::Euler().
pub fn quat_to_ue_euler(q: FQuat) -> [f64; 3] {
    quat_to_rotator(q).to_euler()
}

/// Compose quaternion from Euler angles in the given rotation order matching AnimationCore::QuatFromEuler.
pub fn quat_from_euler_order(euler_deg: [f64; 3], order: ERigVMEulerRotationOrder) -> FQuat {
    let x = -euler_deg[0].to_radians();
    let y = -euler_deg[1].to_radians();
    let z = euler_deg[2].to_radians();
    let (sx, cx) = (x * 0.5).sin_cos();
    let (sy, cy) = (y * 0.5).sin_cos();
    let (sz, cz) = (z * 0.5).sin_cos();
    let q = match order {
        ERigVMEulerRotationOrder::Xyz => FQuat([
            sx * cy * cz - cx * sy * sz,
            cx * sy * cz + sx * cy * sz,
            cx * cy * sz - sx * sy * cz,
            cx * cy * cz + sx * sy * sz,
        ]),
        ERigVMEulerRotationOrder::Xzy => FQuat([
            sx * cy * cz + cx * sy * sz,
            cx * sy * cz + sx * cy * sz,
            cx * cy * sz - sx * sy * cz,
            cx * cy * cz - sx * sy * sz,
        ]),
        ERigVMEulerRotationOrder::Yxz => FQuat([
            sx * cy * cz - cx * sy * sz,
            cx * sy * cz + sx * cy * sz,
            cx * cy * sz + sx * sy * cz,
            cx * cy * cz - sx * sy * sz,
        ]),
        ERigVMEulerRotationOrder::Yzx => FQuat([
            sx * cy * cz - cx * sy * sz,
            cx * sy * cz - sx * cy * sz,
            cx * cy * sz + sx * sy * cz,
            cx * cy * cz + sx * sy * sz,
        ]),
        ERigVMEulerRotationOrder::Zxy => FQuat([
            sx * cy * cz + cx * sy * sz,
            cx * sy * cz - sx * cy * sz,
            cx * cy * sz - sx * sy * cz,
            cx * cy * cz + sx * sy * sz,
        ]),
        ERigVMEulerRotationOrder::Zyx => FQuat([
            sx * cy * cz + cx * sy * sz,
            cx * sy * cz - sx * cy * sz,
            cx * cy * sz + sx * sy * cz,
            cx * cy * cz - sx * sy * sz,
        ]),
    };
    math_lib::quat_normalize(q)
}

/// Extract Euler angles (degrees) from quaternion for the given order matching AnimationCore::EulerFromQuat.
pub fn euler_from_quat_order(q: FQuat, order: ERigVMEulerRotationOrder) -> [f64; 3] {
    const KINDA_SMALL: f64 = 1.0e-4;
    let [x, y, z, w] = math_lib::quat_normalize(q).0;
    let (x2, y2, z2) = (x * 2.0, y * 2.0, z * 2.0);
    let (xx2, xy2, xz2) = (x * x2, x * y2, x * z2);
    let (yy2, yz2, zz2) = (y * y2, y * z2, z * z2);
    let (wx2, wy2, wz2) = (w * x2, w * y2, w * z2);
    let ax = [1.0 - (yy2 + zz2), xy2 - wz2, xz2 + wy2];
    let ay = [xy2 + wz2, 1.0 - (xx2 + zz2), yz2 - wx2];
    let az = [xz2 - wy2, yz2 + wx2, 1.0 - (xx2 + yy2)];
    let (rx, ry, rz) = match order {
        ERigVMEulerRotationOrder::Xyz => {
            let ry = (-az[0].clamp(-1.0, 1.0)).asin();
            if az[0].abs() < 1.0 - KINDA_SMALL {
                (az[1].atan2(az[2]), ry, ay[0].atan2(ax[0]))
            } else {
                (0.0, ry, (-ax[1]).atan2(ay[1]))
            }
        }
        ERigVMEulerRotationOrder::Xzy => {
            let rz = ay[0].clamp(-1.0, 1.0).asin();
            if ay[0].abs() < 1.0 - KINDA_SMALL {
                ((-ay[2]).atan2(ay[1]), (-az[0]).atan2(ax[0]), rz)
            } else {
                (0.0, ax[2].atan2(az[2]), rz)
            }
        }
        ERigVMEulerRotationOrder::Yxz => {
            let rx = az[1].clamp(-1.0, 1.0).asin();
            if az[1].abs() < 1.0 - KINDA_SMALL {
                (rx, (-az[0]).atan2(az[2]), (-ax[1]).atan2(ay[1]))
            } else {
                (rx, 0.0, ay[0].atan2(ax[0]))
            }
        }
        ERigVMEulerRotationOrder::Yzx => {
            let rz = (-ax[1].clamp(-1.0, 1.0)).asin();
            if ax[1].abs() < 1.0 - KINDA_SMALL {
                (az[1].atan2(ay[1]), ax[2].atan2(ax[0]), rz)
            } else {
                ((-ay[2]).atan2(az[2]), 0.0, rz)
            }
        }
        ERigVMEulerRotationOrder::Zxy => {
            let rx = (-ay[2].clamp(-1.0, 1.0)).asin();
            if ay[2].abs() < 1.0 - KINDA_SMALL {
                (rx, ax[2].atan2(az[2]), ay[0].atan2(ay[1]))
            } else {
                (rx, (-az[0]).atan2(ax[0]), 0.0)
            }
        }
        ERigVMEulerRotationOrder::Zyx => {
            let ry = ax[2].clamp(-1.0, 1.0).asin();
            if ax[2].abs() < 1.0 - KINDA_SMALL {
                ((-ay[2]).atan2(az[2]), ry, (-ax[1]).atan2(ax[0]))
            } else {
                (az[1].atan2(ay[1]), ry, 0.0)
            }
        }
    };
    [(-rx).to_degrees(), (-ry).to_degrees(), rz.to_degrees()]
}

/// Complete quaternion math node suite matching UE 6 RigVMFunction_MathQuaternion.
pub struct FRigVMFunctionMathQuaternionOps;

impl FRigVMFunctionMathQuaternionOps {
    /// Construct a quaternion from (X, Y, Z, W).
    pub fn make(x: f64, y: f64, z: f64, w: f64) -> FQuat {
        FQuat([x, y, z, w])
    }

    /// Construct a quaternion from an axis and angle in radians, warning when axis is nearly zero.
    pub fn from_axis_and_angle(axis: [f64; 3], angle: f32, log: Option<&mut FRigVMLog>) -> FQuat {
        let len = math_lib::vec3_len(axis);
        if len < 1.0e-4 {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathQuaternionFromAxisAndAngle",
                    0,
                    "Axis is nearly zero",
                );
            }
            return FQuat([0.0, 0.0, 0.0, 1.0]);
        }
        math_lib::quat_from_axis_angle(math_lib::vec3_scale(axis, 1.0 / len), f64::from(angle))
    }

    /// Construct a quaternion from Euler angles and rotation order.
    pub fn from_euler(euler: [f64; 3], order: ERigVMEulerRotationOrder) -> FQuat {
        quat_from_euler_order(euler, order)
    }

    /// Construct a quaternion from an Unreal FRotator.
    pub fn from_rotator(rotator: FRigVMRotator) -> FQuat {
        rotator.to_quat()
    }

    /// Construct the shortest-arc quaternion aligning vector A onto vector B.
    pub fn from_two_vectors(a: [f64; 3], b: [f64; 3]) -> FQuat {
        if math_lib::vec3_len(a) < 1.0e-4 || math_lib::vec3_len(b) < 1.0e-4 {
            return FQuat([0.0, 0.0, 0.0, 1.0]);
        }
        FRigVMMathLibrary::find_quat_between_vectors(a, b)
    }

    /// Extract normalized axis and wrapped angle in [-PI, PI] matching MathQuaternionToAxisAndAngle.
    pub fn to_axis_and_angle(value: FQuat) -> ([f64; 3], f32) {
        let [x, y, z, w] = math_lib::quat_normalize(value).0;
        let sin_sq = (1.0 - w * w).max(0.0);
        let mut angle = (2.0 * w.clamp(-1.0, 1.0).acos()) as f32;
        let mut axis = if sin_sq > 1.0e-8 {
            let inv = 1.0 / sin_sq.sqrt();
            [x * inv, y * inv, z * inv]
        } else {
            [1.0, 0.0, 0.0]
        };
        if math_lib::vec3_len(axis) < 1.0e-4 {
            axis = [1.0, 0.0, 0.0];
            angle = 0.0;
        }
        let mut sign = if angle < 0.0 { -1.0f32 } else { 1.0f32 };
        angle = angle.abs();
        let two_pi = TAU as f32;
        let pi = PI as f32;
        if angle > two_pi {
            angle %= two_pi;
        }
        if angle > pi {
            angle = two_pi - angle;
            sign = -sign;
        }
        (axis, angle * sign)
    }

    /// Extract (Forward=+X, Right=+Y, Up=+Z) basis vectors from Value.
    pub fn to_vectors(value: FQuat) -> ([f64; 3], [f64; 3], [f64; 3]) {
        math_lib::quat_axes(math_lib::quat_normalize(value))
    }

    /// Scale a quaternion's rotation angle by Factor.
    pub fn scale(value: FQuat, factor: f32) -> FQuat {
        let (axis, angle) = Self::to_axis_and_angle(value);
        math_lib::quat_from_axis_angle(axis, f64::from(angle * factor))
    }

    /// Convert quaternion to Euler angles (degrees) in RotationOrder.
    pub fn to_euler(value: FQuat, order: ERigVMEulerRotationOrder) -> [f64; 3] {
        euler_from_quat_order(value, order)
    }

    /// Convert quaternion to Unreal FRotator.
    pub fn to_rotator(value: FQuat) -> FRigVMRotator {
        quat_to_rotator(value)
    }

    /// Multiply two quaternions (A * B).
    pub fn mul(a: FQuat, b: FQuat) -> FQuat {
        math_lib::quat_mul(a, b)
    }

    /// Compute the inverse of a unit quaternion.
    pub fn inverse(value: FQuat) -> FQuat {
        math_lib::quat_inverse(math_lib::quat_normalize(value))
    }

    /// Spherical linear interpolation between A and B at T.
    pub fn slerp(a: FQuat, b: FQuat, t: f32) -> FQuat {
        math_lib::quat_slerp(a, b, f64::from(t))
    }

    /// Interpolate quaternion A toward B at InterpolationSpeed over DeltaTime matching FMath::QInterpTo.
    pub fn q_interp_to(a: FQuat, b: FQuat, delta_time: f32, interp_speed: f32) -> FQuat {
        if interp_speed <= 0.0 {
            return b;
        }
        let alpha = (delta_time * interp_speed).clamp(0.0, 1.0);
        math_lib::quat_slerp(a, b, f64::from(alpha))
    }

    /// Return exact component equality A == B.
    pub fn equals(a: FQuat, b: FQuat) -> bool {
        a == b
    }

    /// Return exact component inequality A != B.
    pub fn not_equals(a: FQuat, b: FQuat) -> bool {
        a != b
    }

    /// Select IfTrue or IfFalse based on Condition.
    pub fn select_bool(condition: bool, if_true: FQuat, if_false: FQuat) -> FQuat {
        if condition { if_true } else { if_false }
    }

    /// Compute 4D dot product A | B.
    pub fn dot(a: FQuat, b: FQuat) -> f32 {
        (a.0[0] * b.0[0] + a.0[1] * b.0[1] + a.0[2] * b.0[2] + a.0[3] * b.0[3]) as f32
    }

    /// Normalize Value to unit length.
    pub fn unit(value: FQuat) -> FQuat {
        math_lib::quat_normalize(value)
    }

    /// Rotate Vector by quaternion Transform.
    pub fn rotate_vector(transform: FQuat, vector: [f64; 3]) -> [f64; 3] {
        math_lib::quat_rotate_vector(math_lib::quat_normalize(transform), vector)
    }

    /// Extract basis axis X, Y, or Z from Quaternion.
    pub fn get_axis(quaternion: FQuat, axis: ERigVMAxis) -> [f64; 3] {
        let (x, y, z) = math_lib::quat_axes(math_lib::quat_normalize(quaternion));
        match axis {
            ERigVMAxis::X | ERigVMAxis::None => x,
            ERigVMAxis::Y => y,
            ERigVMAxis::Z => z,
        }
    }

    /// Decompose Input into (Swing, Twist) around TwistAxis matching FQuat::ToSwingTwist.
    pub fn swing_twist(input: FQuat, twist_axis: [f64; 3]) -> (FQuat, FQuat) {
        let axis = math_lib::vec3_safe_normal(twist_axis);
        if math_lib::vec3_len(axis) < 1.0e-4 {
            let id = FQuat([0.0, 0.0, 0.0, 1.0]);
            return (id, id);
        }
        let q = math_lib::quat_normalize(input);
        let proj = math_lib::vec3_scale(axis, math_lib::vec3_dot([q.0[0], q.0[1], q.0[2]], axis));
        let twist = math_lib::quat_normalize(FQuat([proj[0], proj[1], proj[2], q.0[3]]));
        let swing = math_lib::quat_normalize(math_lib::quat_mul(q, math_lib::quat_inverse(twist)));
        (swing, twist)
    }

    /// Compute Local = (Parent^-1 * Global).Normalized().
    pub fn make_relative(global: FQuat, parent: FQuat) -> FQuat {
        math_lib::quat_normalize(math_lib::quat_mul(
            math_lib::quat_inverse(math_lib::quat_normalize(parent)),
            global,
        ))
    }

    /// Compute Global = (Parent * Local).Normalized().
    pub fn make_absolute(local: FQuat, parent: FQuat) -> FQuat {
        math_lib::quat_normalize(math_lib::quat_mul(parent, local))
    }

    /// Mirror rotation quaternion across MirrorAxis relative to CentralTransform.
    pub fn mirror_transform(
        value: FQuat,
        mirror_axis: ERigVMAxis,
        axis_to_flip: ERigVMAxis,
        central_transform: &FTransform,
    ) -> FQuat {
        let mut xform = FTransform::identity();
        xform.rotation = value;
        let settings = math_lib::FRigVMMirrorSettings {
            mirror_axis,
            axis_to_flip,
            search_string: String::new(),
            replace_string: String::new(),
        };
        let local = math_lib::transform_get_relative(&xform, central_transform);
        let mirrored = settings.mirror_transform(&local);
        math_lib::transform_multiply(&mirrored, central_transform).rotation
    }

    /// Build orientation quaternion pointing +X along Value matching FVector::ToOrientationQuat.
    pub fn from_x_vector(value: [f64; 3]) -> FQuat {
        let n = math_lib::vec3_safe_normal(value);
        if math_lib::vec3_len(n) < 1.0e-4 {
            return FQuat([0.0, 0.0, 0.0, 1.0]);
        }
        let yaw = n[1].atan2(n[0]).to_degrees();
        let pitch = n[2].atan2((n[0] * n[0] + n[1] * n[1]).sqrt()).to_degrees();
        FRigVMRotator::new(pitch, yaw, 0.0).to_quat()
    }
}
