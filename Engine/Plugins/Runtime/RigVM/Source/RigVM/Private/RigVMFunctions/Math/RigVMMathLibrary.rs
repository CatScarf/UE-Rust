use std::f64::consts::{FRAC_PI_2, PI};
use ue_core::transform::{FQuat, FTransform};

/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f64 = 1.0e-8;

/// 3D axis selector matching UE 6 EAxis::Type.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigVMAxis {
    None,
    #[default]
    X,
    Y,
    Z,
}

/// Euler rotation order matching UE 6 EEulerRotationOrder.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigVMEulerRotationOrder {
    #[default]
    Xyz,
    Xzy,
    Yxz,
    Yzx,
    Zxy,
    Zyx,
}

/// Spatial clamping geometry mode matching UE 6 ERigVMClampSpatialMode::Type.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigVMClampSpatialMode {
    Plane,
    Cylinder,
    #[default]
    Sphere,
    Capsule,
}

/// Easing curve selector matching UE 6 ERigVMAnimEasingType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigVMAnimEasingType {
    #[default]
    Linear,
    QuadraticEaseIn,
    QuadraticEaseOut,
    QuadraticEaseInOut,
    CubicEaseIn,
    CubicEaseOut,
    CubicEaseInOut,
    QuarticEaseIn,
    QuarticEaseOut,
    QuarticEaseInOut,
    QuinticEaseIn,
    QuinticEaseOut,
    QuinticEaseInOut,
    SineEaseIn,
    SineEaseOut,
    SineEaseInOut,
    CircularEaseIn,
    CircularEaseOut,
    CircularEaseInOut,
    ExponentialEaseIn,
    ExponentialEaseOut,
    ExponentialEaseInOut,
    ElasticEaseIn,
    ElasticEaseOut,
    ElasticEaseInOut,
    BackEaseIn,
    BackEaseOut,
    BackEaseInOut,
    BounceEaseIn,
    BounceEaseOut,
    BounceEaseInOut,
}

/// Integration scheme selector matching UE 6 ERigVMSimPointIntegrateType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERigVMSimPointIntegrateType {
    #[default]
    Verlet,
    SemiExplicitEuler,
}

/// Cubic Bezier control points matching UE 6 FRigVMFourPointBezier.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFourPointBezier {
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub c: [f64; 3],
    pub d: [f64; 3],
}

/// Mirror axis settings matching UE 6 FRigVMMirrorSettings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMMirrorSettings {
    pub mirror_axis: ERigVMAxis,
    pub axis_to_flip: ERigVMAxis,
    pub search_string: String,
    pub replace_string: String,
}

impl Default for FRigVMMirrorSettings {
    /// Construct UE 6 default mirror settings (MirrorAxis=X, AxisToFlip=Z).
    fn default() -> Self {
        Self {
            mirror_axis: ERigVMAxis::X,
            axis_to_flip: ERigVMAxis::Z,
            search_string: String::new(),
            replace_string: String::new(),
        }
    }
}

impl FRigVMMirrorSettings {
    /// Mirror a 3D vector across MirrorAxis matching UE 6 FVector::MirrorByVector.
    pub fn mirror_vector(&self, v: [f64; 3]) -> [f64; 3] {
        match self.mirror_axis {
            ERigVMAxis::X => [-v[0], v[1], v[2]],
            ERigVMAxis::Y => [v[0], -v[1], v[2]],
            ERigVMAxis::Z => [v[0], v[1], -v[2]],
            ERigVMAxis::None => v,
        }
    }

    /// Mirror a transform position and orientation matching UE 6 FRigVMMirrorSettings::MirrorTransform.
    pub fn mirror_transform(&self, xform: &FTransform) -> FTransform {
        let mut out = *xform;
        out.translation = self.mirror_vector(xform.translation);
        let q = quat_normalize(xform.rotation);
        let (ax, ay, az) = quat_axes(q);
        let mirrored_rot = match self.axis_to_flip {
            ERigVMAxis::X => {
                let y = self.mirror_vector(ay);
                let z = self.mirror_vector(az);
                quat_from_yz(y, z)
            }
            ERigVMAxis::Y => {
                let x = self.mirror_vector(ax);
                let z = self.mirror_vector(az);
                quat_from_xz(x, z)
            }
            ERigVMAxis::Z | ERigVMAxis::None => {
                let x = self.mirror_vector(ax);
                let y = self.mirror_vector(ay);
                quat_from_xy(x, y)
            }
        };
        out.rotation = mirrored_rot;
        out
    }
}

/// Simulated mass point matching UE 6 FRigVMSimPoint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMSimPoint {
    pub mass: f32,
    pub size: f32,
    pub linear_damping: f32,
    pub inherit_motion: f32,
    pub position: [f64; 3],
    pub linear_velocity: [f64; 3],
}

impl Default for FRigVMSimPoint {
    /// Construct a mass-1 simulation point with UE 6 default 0.01 linear damping.
    fn default() -> Self {
        Self {
            mass: 1.0,
            size: 0.0,
            linear_damping: 0.01,
            inherit_motion: 0.0,
            position: [0.0; 3],
            linear_velocity: [0.0; 3],
        }
    }
}

impl FRigVMSimPoint {
    /// Integrate one step using UE 6 Verlet blended-velocity update.
    pub fn integrate_verlet(&self, force: [f64; 3], blend: f32, delta_time: f32) -> Self {
        let mut point = *self;
        if f64::from(point.mass) > SMALL_NUMBER {
            let alpha = f64::from((blend * delta_time).clamp(0.0, 1.0));
            let damp = f64::from((1.0 - self.linear_damping).clamp(0.0, 1.0));
            let inv_mass = 1.0 / f64::from(point.mass);
            let target_vel = vec3_scale(force, inv_mass);
            let blended = vec3_lerp(point.linear_velocity, target_vel, alpha);
            point.linear_velocity = vec3_scale(blended, damp);
            point.position = vec3_add(
                point.position,
                vec3_scale(point.linear_velocity, f64::from(delta_time)),
            );
        }
        point
    }

    /// Integrate one step using UE 6 semi-explicit Euler integration.
    pub fn integrate_semi_explicit_euler(&self, force: [f64; 3], delta_time: f32) -> Self {
        let mut point = *self;
        if f64::from(point.mass) > SMALL_NUMBER {
            let dt = f64::from(delta_time);
            let inv_mass = 1.0 / f64::from(point.mass);
            let accel = vec3_scale(force, dt * inv_mass);
            let damp = vec3_scale(self.linear_velocity, f64::from(self.linear_damping));
            point.linear_velocity = vec3_sub(vec3_add(point.linear_velocity, accel), damp);
            point.position = vec3_add(point.position, vec3_scale(point.linear_velocity, dt));
        }
        point
    }
}

/// Core math library helpers matching UE 6 FRigVMMathLibrary.
pub struct FRigVMMathLibrary;

impl FRigVMMathLibrary {
    /// Return the angle in radians between two 3D vectors (0 when either is nearly zero).
    pub fn angle_between(a: [f64; 3], b: [f64; 3]) -> f32 {
        let la = vec3_len(a);
        let lb = vec3_len(b);
        if la < 1.0e-4 || lb < 1.0e-4 {
            return 0.0;
        }
        (vec3_dot(a, b) / (la * lb)).clamp(-1.0, 1.0).acos() as f32
    }

    /// Evaluate a four-point cubic Bezier curve and normalized tangent at parameter T.
    pub fn four_point_bezier(bezier: &FRigVMFourPointBezier, t: f32) -> ([f64; 3], [f64; 3]) {
        let td = f64::from(t);
        let ab = vec3_lerp(bezier.a, bezier.b, td);
        let bc = vec3_lerp(bezier.b, bezier.c, td);
        let cd = vec3_lerp(bezier.c, bezier.d, td);
        let abbc = vec3_lerp(ab, bc, td);
        let bccd = vec3_lerp(bc, cd, td);
        let pos = vec3_lerp(abbc, bccd, td);
        let tan = vec3_safe_normal(vec3_sub(bccd, abbc));
        (pos, tan)
    }

    /// Evaluate one of UE 6's 31 AHEasing curves for input Value in [0, 1].
    pub fn ease_float(value: f32, easing_type: ERigVMAnimEasingType) -> f32 {
        let p = f64::from(value);
        let out = match easing_type {
            ERigVMAnimEasingType::Linear => p,
            ERigVMAnimEasingType::QuadraticEaseIn => p * p,
            ERigVMAnimEasingType::QuadraticEaseOut => -(p * (p - 2.0)),
            ERigVMAnimEasingType::QuadraticEaseInOut => {
                if p < 0.5 {
                    2.0 * p * p
                } else {
                    (-2.0 * p * p) + (4.0 * p) - 1.0
                }
            }
            ERigVMAnimEasingType::CubicEaseIn => p * p * p,
            ERigVMAnimEasingType::CubicEaseOut => {
                let f = p - 1.0;
                f * f * f + 1.0
            }
            ERigVMAnimEasingType::CubicEaseInOut => {
                if p < 0.5 {
                    4.0 * p * p * p
                } else {
                    let f = (2.0 * p) - 2.0;
                    0.5 * f * f * f + 1.0
                }
            }
            ERigVMAnimEasingType::QuarticEaseIn => p * p * p * p,
            ERigVMAnimEasingType::QuarticEaseOut => {
                let f = p - 1.0;
                f * f * f * (1.0 - p) + 1.0
            }
            ERigVMAnimEasingType::QuarticEaseInOut => {
                if p < 0.5 {
                    8.0 * p * p * p * p
                } else {
                    let f = p - 1.0;
                    -8.0 * f * f * f * f + 1.0
                }
            }
            ERigVMAnimEasingType::QuinticEaseIn => p * p * p * p * p,
            ERigVMAnimEasingType::QuinticEaseOut => {
                let f = p - 1.0;
                f * f * f * f * f + 1.0
            }
            ERigVMAnimEasingType::QuinticEaseInOut => {
                if p < 0.5 {
                    16.0 * p * p * p * p * p
                } else {
                    let f = (2.0 * p) - 2.0;
                    0.5 * f * f * f * f * f + 1.0
                }
            }
            ERigVMAnimEasingType::SineEaseIn => ((p - 1.0) * FRAC_PI_2).sin() + 1.0,
            ERigVMAnimEasingType::SineEaseOut => (p * FRAC_PI_2).sin(),
            ERigVMAnimEasingType::SineEaseInOut => 0.5 * (1.0 - (p * PI).cos()),
            ERigVMAnimEasingType::CircularEaseIn => 1.0 - (1.0 - (p * p)).max(0.0).sqrt(),
            ERigVMAnimEasingType::CircularEaseOut => ((2.0 - p) * p).max(0.0).sqrt(),
            ERigVMAnimEasingType::CircularEaseInOut => {
                if p < 0.5 {
                    0.5 * (1.0 - (1.0 - 4.0 * (p * p)).max(0.0).sqrt())
                } else {
                    0.5 * ((-(2.0 * p - 3.0) * (2.0 * p - 1.0)).max(0.0).sqrt() + 1.0)
                }
            }
            ERigVMAnimEasingType::ExponentialEaseIn => {
                if p == 0.0 {
                    0.0
                } else {
                    2.0_f64.powf(10.0 * (p - 1.0))
                }
            }
            ERigVMAnimEasingType::ExponentialEaseOut => {
                if p == 1.0 {
                    1.0
                } else {
                    1.0 - 2.0_f64.powf(-10.0 * p)
                }
            }
            ERigVMAnimEasingType::ExponentialEaseInOut => {
                if p == 0.0 || p == 1.0 {
                    p
                } else if p < 0.5 {
                    0.5 * 2.0_f64.powf(20.0 * p - 10.0)
                } else {
                    -0.5 * 2.0_f64.powf(-20.0 * p + 10.0) + 1.0
                }
            }
            ERigVMAnimEasingType::ElasticEaseIn => {
                (13.0 * FRAC_PI_2 * p).sin() * 2.0_f64.powf(10.0 * (p - 1.0))
            }
            ERigVMAnimEasingType::ElasticEaseOut => {
                (-13.0 * FRAC_PI_2 * (p + 1.0)).sin() * 2.0_f64.powf(-10.0 * p) + 1.0
            }
            ERigVMAnimEasingType::ElasticEaseInOut => {
                if p < 0.5 {
                    0.5 * (13.0 * FRAC_PI_2 * (2.0 * p)).sin()
                        * 2.0_f64.powf(10.0 * (2.0 * p - 1.0))
                } else {
                    0.5 * ((-13.0 * FRAC_PI_2 * (2.0 * p - 1.0 + 1.0)).sin()
                        * 2.0_f64.powf(-10.0 * (2.0 * p - 1.0))
                        + 2.0)
                }
            }
            ERigVMAnimEasingType::BackEaseIn => p * p * p - p * (p * PI).sin(),
            ERigVMAnimEasingType::BackEaseOut => {
                let f = 1.0 - p;
                1.0 - (f * f * f - f * (f * PI).sin())
            }
            ERigVMAnimEasingType::BackEaseInOut => {
                if p < 0.5 {
                    let f = 2.0 * p;
                    0.5 * (f * f * f - f * (f * PI).sin())
                } else {
                    let f = 1.0 - (2.0 * p - 1.0);
                    0.5 * (1.0 - (f * f * f - f * (f * PI).sin())) + 0.5
                }
            }
            ERigVMAnimEasingType::BounceEaseIn => 1.0 - bounce_ease_out(1.0 - p),
            ERigVMAnimEasingType::BounceEaseOut => bounce_ease_out(p),
            ERigVMAnimEasingType::BounceEaseInOut => {
                if p < 0.5 {
                    0.5 * (1.0 - bounce_ease_out(1.0 - p * 2.0))
                } else {
                    0.5 * bounce_ease_out(p * 2.0 - 1.0) + 0.5
                }
            }
        };
        out as f32
    }

    /// Interpolate two transforms using linear translation/scale and shortest-arc Slerp rotation.
    pub fn lerp_transform(a: &FTransform, b: &FTransform, t: f32) -> FTransform {
        let td = f64::from(t);
        FTransform {
            translation: vec3_lerp(a.translation, b.translation, td),
            rotation: quat_slerp(a.rotation, b.rotation, td),
            scale: vec3_lerp(a.scale, b.scale, td),
        }
    }

    /// Clamp a world-space point against a Plane, Cylinder, Sphere, or Capsule volume in Space.
    pub fn clamp_spatially(
        value: [f64; 3],
        axis: ERigVMAxis,
        mode: ERigVMClampSpatialMode,
        minimum: f32,
        mut maximum: f32,
        mut space: FTransform,
    ) -> [f64; 3] {
        let mut local = transform_inverse_position(&space, value);
        let clamp_val = |v: f64, lo: f32, hi: f32| -> f64 {
            if hi <= lo || f64::from(hi) < SMALL_NUMBER {
                v.max(f64::from(lo))
            } else {
                v.clamp(f64::from(lo), f64::from(hi))
            }
        };
        match mode {
            ERigVMClampSpatialMode::Plane => match axis {
                ERigVMAxis::X => local[0] = clamp_val(local[0], minimum, maximum),
                ERigVMAxis::Y => local[1] = clamp_val(local[1], minimum, maximum),
                ERigVMAxis::Z | ERigVMAxis::None => {
                    local[2] = clamp_val(local[2], minimum, maximum);
                }
            },
            ERigVMClampSpatialMode::Cylinder => {
                clamp_cylinder(&mut local, axis, minimum, maximum, clamp_val);
            }
            ERigVMClampSpatialMode::Capsule => {
                let radius = minimum;
                if maximum < radius * 2.0 {
                    maximum = 0.0;
                    clamp_sphere(&mut local, minimum, maximum, clamp_val);
                } else {
                    let length = maximum.max(radius * 2.0);
                    let half_cyl = f64::from(length * 0.5 - radius);
                    let normal = match axis {
                        ERigVMAxis::X => [1.0, 0.0, 0.0],
                        ERigVMAxis::Y => [0.0, 1.0, 0.0],
                        ERigVMAxis::Z | ERigVMAxis::None => [0.0, 0.0, 1.0],
                    };
                    let dot = vec3_dot(normal, local);
                    if dot.abs() < half_cyl {
                        maximum = 0.0;
                        clamp_cylinder(&mut local, axis, minimum, maximum, clamp_val);
                    } else {
                        let sign = if dot >= 0.0 { 1.0 } else { -1.0 };
                        let local_center = vec3_scale(normal, sign * half_cyl);
                        let offset = FTransform {
                            translation: local_center,
                            rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
                            scale: [1.0, 1.0, 1.0],
                        };
                        space = transform_multiply(&offset, &space);
                        local = transform_inverse_position(&space, value);
                        clamp_sphere(&mut local, minimum, maximum, clamp_val);
                    }
                }
            }
            ERigVMClampSpatialMode::Sphere => {
                clamp_sphere(&mut local, minimum, maximum, clamp_val);
            }
        }
        transform_position(&space, local)
    }

    /// Find the shortest rotation quaternion aligning vector A onto vector B.
    pub fn find_quat_between_vectors(a: [f64; 3], b: [f64; 3]) -> FQuat {
        Self::find_quat_between_normals(vec3_safe_normal(a), vec3_safe_normal(b))
    }

    /// Find the shortest rotation quaternion aligning unit normal A onto unit normal B.
    pub fn find_quat_between_normals(a: [f64; 3], b: [f64; 3]) -> FQuat {
        let dot = vec3_dot(a, b);
        let w = 1.0 + dot;
        if w < SMALL_NUMBER {
            let w2 = 2.0 - w;
            let q = quat_normalize(FQuat([
                -a[1] * b[2] + a[2] * b[1],
                -a[2] * b[0] + a[0] * b[2],
                -a[0] * b[1] + a[1] * b[0],
                w2,
            ]));
            let normal = if a[0].abs() > a[1].abs() {
                [0.0, 1.0, 0.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            let binormal = vec3_cross(a, normal);
            let tau = vec3_safe_normal(vec3_cross(a, binormal));
            return quat_normalize(quat_mul(q, quat_from_axis_angle(tau, PI)));
        }
        quat_normalize(FQuat([
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
            w,
        ]))
    }

    /// Return the equivalent dual Euler angle triple for a given rotation order.
    pub fn get_equivalent_euler_angle(
        euler: [f64; 3],
        order: ERigVMEulerRotationOrder,
    ) -> [f64; 3] {
        let mut other = match order {
            ERigVMEulerRotationOrder::Xyz | ERigVMEulerRotationOrder::Zyx => {
                [euler[0] + 180.0, 180.0 - euler[1], euler[2] + 180.0]
            }
            ERigVMEulerRotationOrder::Xzy | ERigVMEulerRotationOrder::Yzx => {
                [euler[0] + 180.0, euler[1] + 180.0, 180.0 - euler[2]]
            }
            ERigVMEulerRotationOrder::Yxz | ERigVMEulerRotationOrder::Zxy => {
                [180.0 - euler[0], euler[1] + 180.0, euler[2] + 180.0]
            }
        };
        for angle in &mut other {
            *angle = unwind_degrees(*angle);
        }
        other
    }

    /// Choose whichever Euler triple A or B has smaller L1 distance to Base.
    pub fn choose_better_euler_angle_for_axis_filter(
        base: [f64; 3],
        a: [f64; 3],
        b: [f64; 3],
    ) -> [f64; 3] {
        let d1 = (a[0] - base[0]).abs() + (a[1] - base[1]).abs() + (a[2] - base[2]).abs();
        let d2 = (b[0] - base[0]).abs() + (b[1] - base[1]).abs() + (b[2] - base[2]).abs();
        if d1 < d2 { a } else { b }
    }
}

/// Evaluate Robert Penner / AHEasing BounceEaseOut.
fn bounce_ease_out(p: f64) -> f64 {
    if p < 4.0 / 11.0 {
        (121.0 * p * p) / 16.0
    } else if p < 8.0 / 11.0 {
        (363.0 / 40.0 * p * p) - (99.0 / 10.0 * p) + 17.0 / 5.0
    } else if p < 9.0 / 10.0 {
        (4356.0 / 361.0 * p * p) - (35442.0 / 1805.0 * p) + 16061.0 / 1805.0
    } else {
        (54.0 / 5.0 * p * p) - (513.0 / 25.0 * p) + 268.0 / 25.0
    }
}

/// Clamp local point onto a cylinder around Axis.
fn clamp_cylinder(
    local: &mut [f64; 3],
    axis: ERigVMAxis,
    minimum: f32,
    maximum: f32,
    clamp_val: impl Fn(f64, f32, f32) -> f64,
) {
    let (i, j) = match axis {
        ERigVMAxis::X => (1usize, 2usize),
        ERigVMAxis::Y => (0usize, 2usize),
        ERigVMAxis::Z | ERigVMAxis::None => (0usize, 1usize),
    };
    let len = (local[i] * local[i] + local[j] * local[j]).sqrt();
    if len > 1.0e-4 {
        let scale = clamp_val(len, minimum, maximum) / len;
        local[i] *= scale;
        local[j] *= scale;
    }
}

/// Clamp local point radially onto a sphere centered at origin.
fn clamp_sphere(
    local: &mut [f64; 3],
    minimum: f32,
    maximum: f32,
    clamp_val: impl Fn(f64, f32, f32) -> f64,
) {
    let len = vec3_len(*local);
    if len > 1.0e-4 {
        let scale = clamp_val(len, minimum, maximum) / len;
        *local = vec3_scale(*local, scale);
    }
}

/// Wrap an angle in degrees into [-180, 180].
pub fn unwind_degrees(mut a: f64) -> f64 {
    while a > 180.0 {
        a -= 360.0;
    }
    while a < -180.0 {
        a += 360.0;
    }
    a
}

/// Add two 3D vectors component-wise.
pub fn vec3_add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Subtract 3D vector b from a.
pub fn vec3_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Scale a 3D vector by a scalar.
pub fn vec3_scale(v: [f64; 3], s: f64) -> [f64; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// Multiply two 3D vectors component-wise.
pub fn vec3_mul(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

/// Linearly interpolate between two 3D vectors.
pub fn vec3_lerp(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Compute the dot product of two 3D vectors.
pub fn vec3_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Compute the cross product of two 3D vectors.
pub fn vec3_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Compute the Euclidean length of a 3D vector.
pub fn vec3_len(v: [f64; 3]) -> f64 {
    vec3_dot(v, v).sqrt()
}

/// Safely normalize a 3D vector, returning zero when nearly degenerate.
pub fn vec3_safe_normal(v: [f64; 3]) -> [f64; 3] {
    let len_sq = vec3_dot(v, v);
    if len_sq > SMALL_NUMBER {
        vec3_scale(v, 1.0 / len_sq.sqrt())
    } else {
        [0.0; 3]
    }
}

/// Normalize a quaternion to unit length.
pub fn quat_normalize(q: FQuat) -> FQuat {
    let [x, y, z, w] = q.0;
    let len_sq = x * x + y * y + z * z + w * w;
    if len_sq > SMALL_NUMBER {
        let inv = 1.0 / len_sq.sqrt();
        FQuat([x * inv, y * inv, z * inv, w * inv])
    } else {
        FQuat([0.0, 0.0, 0.0, 1.0])
    }
}

/// Return the conjugate/inverse of a unit quaternion.
pub fn quat_inverse(q: FQuat) -> FQuat {
    let [x, y, z, w] = q.0;
    FQuat([-x, -y, -z, w])
}

/// Multiply two quaternions (Hamilton product matching UE FQuat::operator*).
pub fn quat_mul(a: FQuat, b: FQuat) -> FQuat {
    let [ax, ay, az, aw] = a.0;
    let [bx, by, bz, bw] = b.0;
    FQuat([
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ])
}

/// Rotate a 3D vector by a unit quaternion.
pub fn quat_rotate_vector(q: FQuat, v: [f64; 3]) -> [f64; 3] {
    let [qx, qy, qz, qw] = q.0;
    let tx = 2.0 * (qy * v[2] - qz * v[1]);
    let ty = 2.0 * (qz * v[0] - qx * v[2]);
    let tz = 2.0 * (qx * v[1] - qy * v[0]);
    [
        v[0] + qw * tx + (qy * tz - qz * ty),
        v[1] + qw * ty + (qz * tx - qx * tz),
        v[2] + qw * tz + (qx * ty - qy * tx),
    ]
}

/// Construct a quaternion from unit axis and angle in radians.
pub fn quat_from_axis_angle(axis: [f64; 3], angle_rad: f64) -> FQuat {
    let half = 0.5 * angle_rad;
    let (s, c) = half.sin_cos();
    FQuat([axis[0] * s, axis[1] * s, axis[2] * s, c])
}

/// Spherical linear interpolation between two quaternions along the shortest arc.
pub fn quat_slerp(a: FQuat, b: FQuat, t: f64) -> FQuat {
    let qa = quat_normalize(a).0;
    let mut qb = quat_normalize(b).0;
    let mut dot = qa[0] * qb[0] + qa[1] * qb[1] + qa[2] * qb[2] + qa[3] * qb[3];
    if dot < 0.0 {
        dot = -dot;
        qb = [-qb[0], -qb[1], -qb[2], -qb[3]];
    }
    if dot > 0.9999 {
        return quat_normalize(FQuat([
            qa[0] + (qb[0] - qa[0]) * t,
            qa[1] + (qb[1] - qa[1]) * t,
            qa[2] + (qb[2] - qa[2]) * t,
            qa[3] + (qb[3] - qa[3]) * t,
        ]));
    }
    let theta = dot.clamp(-1.0, 1.0).acos();
    let sin_theta = theta.sin();
    let s0 = ((1.0 - t) * theta).sin() / sin_theta;
    let s1 = (t * theta).sin() / sin_theta;
    quat_normalize(FQuat([
        s0 * qa[0] + s1 * qb[0],
        s0 * qa[1] + s1 * qb[1],
        s0 * qa[2] + s1 * qb[2],
        s0 * qa[3] + s1 * qb[3],
    ]))
}

/// Extract orthonormal basis axes (X, Y, Z) from a unit quaternion.
pub fn quat_axes(q: FQuat) -> ([f64; 3], [f64; 3], [f64; 3]) {
    (
        quat_rotate_vector(q, [1.0, 0.0, 0.0]),
        quat_rotate_vector(q, [0.0, 1.0, 0.0]),
        quat_rotate_vector(q, [0.0, 0.0, 1.0]),
    )
}

/// Build a quaternion from orthonormalized X and Y axes matching FRotationMatrix::MakeFromXY.
pub fn quat_from_xy(x: [f64; 3], y: [f64; 3]) -> FQuat {
    let nx = vec3_safe_normal(x);
    let nz = vec3_safe_normal(vec3_cross(nx, y));
    let ny = vec3_cross(nz, nx);
    quat_from_basis(nx, ny, nz)
}

/// Build a quaternion from orthonormalized X and Z axes matching FRotationMatrix::MakeFromXZ.
pub fn quat_from_xz(x: [f64; 3], z: [f64; 3]) -> FQuat {
    let nx = vec3_safe_normal(x);
    let ny = vec3_safe_normal(vec3_cross(z, nx));
    let nz = vec3_cross(nx, ny);
    quat_from_basis(nx, ny, nz)
}

/// Build a quaternion from orthonormalized Y and Z axes matching FRotationMatrix::MakeFromYZ.
pub fn quat_from_yz(y: [f64; 3], z: [f64; 3]) -> FQuat {
    let ny = vec3_safe_normal(y);
    let nx = vec3_safe_normal(vec3_cross(ny, z));
    let nz = vec3_cross(nx, ny);
    quat_from_basis(nx, ny, nz)
}

/// Convert an orthonormal 3x3 basis (rows/columns X, Y, Z) to a unit quaternion.
pub fn quat_from_basis(x: [f64; 3], y: [f64; 3], z: [f64; 3]) -> FQuat {
    let m00 = x[0];
    let m01 = x[1];
    let m02 = x[2];
    let m10 = y[0];
    let m11 = y[1];
    let m12 = y[2];
    let m20 = z[0];
    let m21 = z[1];
    let m22 = z[2];
    let tr = m00 + m11 + m22;
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt();
        let inv = 0.5 / s;
        FQuat([
            (m12 - m21) * inv,
            (m20 - m02) * inv,
            (m01 - m10) * inv,
            0.5 * s,
        ])
    } else if m00 >= m11 && m00 >= m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt();
        let inv = 0.5 / s;
        FQuat([
            0.5 * s,
            (m01 + m10) * inv,
            (m02 + m20) * inv,
            (m12 - m21) * inv,
        ])
    } else if m11 >= m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt();
        let inv = 0.5 / s;
        FQuat([
            (m01 + m10) * inv,
            0.5 * s,
            (m12 + m21) * inv,
            (m20 - m02) * inv,
        ])
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt();
        let inv = 0.5 / s;
        FQuat([
            (m02 + m20) * inv,
            (m12 + m21) * inv,
            0.5 * s,
            (m01 - m10) * inv,
        ])
    };
    quat_normalize(q)
}

/// Transform a 3D point by FTransform (scale -> rotate -> translate).
pub fn transform_position(xform: &FTransform, p: [f64; 3]) -> [f64; 3] {
    vec3_add(
        quat_rotate_vector(xform.rotation, vec3_mul(p, xform.scale)),
        xform.translation,
    )
}

/// Inverse-transform a 3D point by FTransform.
pub fn transform_inverse_position(xform: &FTransform, p: [f64; 3]) -> [f64; 3] {
    let unrotated =
        quat_rotate_vector(quat_inverse(xform.rotation), vec3_sub(p, xform.translation));
    [
        if xform.scale[0].abs() > SMALL_NUMBER {
            unrotated[0] / xform.scale[0]
        } else {
            0.0
        },
        if xform.scale[1].abs() > SMALL_NUMBER {
            unrotated[1] / xform.scale[1]
        } else {
            0.0
        },
        if xform.scale[2].abs() > SMALL_NUMBER {
            unrotated[2] / xform.scale[2]
        } else {
            0.0
        },
    ]
}

/// Multiply two transforms matching UE FTransform::operator* (A * B applies A then B).
pub fn transform_multiply(a: &FTransform, b: &FTransform) -> FTransform {
    FTransform {
        rotation: quat_normalize(quat_mul(b.rotation, a.rotation)),
        scale: vec3_mul(a.scale, b.scale),
        translation: vec3_add(
            quat_rotate_vector(b.rotation, vec3_mul(b.scale, a.translation)),
            b.translation,
        ),
    }
}

/// Compute relative transform matching UE Value.GetRelativeTransform(Other) = Value * Other^-1.
pub fn transform_get_relative(value: &FTransform, other: &FTransform) -> FTransform {
    let inv_scale = [
        if other.scale[0].abs() > SMALL_NUMBER {
            1.0 / other.scale[0]
        } else {
            0.0
        },
        if other.scale[1].abs() > SMALL_NUMBER {
            1.0 / other.scale[1]
        } else {
            0.0
        },
        if other.scale[2].abs() > SMALL_NUMBER {
            1.0 / other.scale[2]
        } else {
            0.0
        },
    ];
    let inv_rot = quat_inverse(other.rotation);
    let rel_scale = vec3_mul(value.scale, inv_scale);
    let rel_rot = quat_normalize(quat_mul(inv_rot, value.rotation));
    let rel_trans = vec3_mul(
        quat_rotate_vector(inv_rot, vec3_sub(value.translation, other.translation)),
        inv_scale,
    );
    FTransform {
        translation: rel_trans,
        rotation: rel_rot,
        scale: rel_scale,
    }
}
