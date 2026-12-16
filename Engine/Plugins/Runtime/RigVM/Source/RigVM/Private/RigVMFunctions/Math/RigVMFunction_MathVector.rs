use crate::rig_vm_function_math_transform::FRigVMFunctionMathTransformOps;
use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_math_library as math_lib;
use crate::rig_vm_math_library::{
    ERigVMAxis, ERigVMClampSpatialMode, FRigVMFourPointBezier, FRigVMMathLibrary,
};
use ue_core::transform::FTransform;

/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f64 = 1.0e-8;
/// Nearly-zero vector threshold matching UE 6 KINDA_SMALL_NUMBER (1e-4).
const KINDA_SMALL_NUMBER: f64 = 1.0e-4;

/// Return true when all components of v satisfy |c| <= tolerance.
fn is_vec_nearly_zero(v: [f64; 3], tol: f64) -> bool {
    v[0].abs() <= tol && v[1].abs() <= tol && v[2].abs() <= tol
}

/// Complete 3D vector math node suite matching UE 6 RigVMFunction_MathVector.
pub struct FRigVMFunctionMathVectorOps;

impl FRigVMFunctionMathVectorOps {
    /// Construct a vector from (X, Y, Z).
    pub fn make(x: f64, y: f64, z: f64) -> [f64; 3] {
        [x, y, z]
    }

    /// Broadcast a float to (Value, Value, Value).
    pub fn from_float(value: f32) -> [f64; 3] {
        let d = f64::from(value);
        [d, d, d]
    }

    /// Broadcast a double to (Value, Value, Value).
    pub fn from_double(value: f64) -> [f64; 3] {
        [value, value, value]
    }

    /// Compute A + B.
    pub fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_add(a, b)
    }

    /// Compute A - B.
    pub fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_sub(a, b)
    }

    /// Compute component-wise A * B.
    pub fn mul(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_mul(a, b)
    }

    /// Scale Value by Factor.
    pub fn scale(value: [f64; 3], factor: f32) -> [f64; 3] {
        math_lib::vec3_scale(value, f64::from(factor))
    }

    /// Component-wise divide A / B, warning and returning zero if any component of B is nearly zero.
    pub fn div(a: [f64; 3], b: [f64; 3], log: Option<&mut FRigVMLog>) -> [f64; 3] {
        if b[0].abs() <= SMALL_NUMBER || b[1].abs() <= SMALL_NUMBER || b[2].abs() <= SMALL_NUMBER {
            if let Some(vm_log) = log {
                for (val, label) in [(b[0], "B.X"), (b[1], "B.Y"), (b[2], "B.Z")] {
                    if val.abs() <= SMALL_NUMBER {
                        vm_log.report(
                            FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                            "MathVectorDiv",
                            0,
                            &format!("{label} is nearly 0.f"),
                        );
                    }
                }
            }
            return [0.0; 3];
        }
        [a[0] / b[0], a[1] / b[1], a[2] / b[2]]
    }

    /// Component-wise fmod(A, B), warning and returning zero if any component of B <= SMALL_NUMBER.
    pub fn modulo(a: [f64; 3], b: [f64; 3], log: Option<&mut FRigVMLog>) -> [f64; 3] {
        if b[0] <= SMALL_NUMBER || b[1] <= SMALL_NUMBER || b[2] <= SMALL_NUMBER {
            if let Some(vm_log) = log {
                for (val, label) in [(b[0], "B.X"), (b[1], "B.Y"), (b[2], "B.Z")] {
                    if val <= SMALL_NUMBER {
                        vm_log.report(
                            FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                            "MathVectorMod",
                            0,
                            &format!("{label} needs to be greater than 0"),
                        );
                    }
                }
            }
            return [0.0; 3];
        }
        [a[0] % b[0], a[1] % b[1], a[2] % b[2]]
    }

    /// Compute component-wise min(A, B).
    pub fn min(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])]
    }

    /// Compute component-wise max(A, B).
    pub fn max(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])]
    }

    /// Negate Value.
    pub fn negate(value: [f64; 3]) -> [f64; 3] {
        [-value[0], -value[1], -value[2]]
    }

    /// Compute component-wise absolute value.
    pub fn abs(value: [f64; 3]) -> [f64; 3] {
        [value[0].abs(), value[1].abs(), value[2].abs()]
    }

    /// Compute component-wise floor.
    pub fn floor(value: [f64; 3]) -> [f64; 3] {
        [value[0].floor(), value[1].floor(), value[2].floor()]
    }

    /// Compute component-wise ceil.
    pub fn ceil(value: [f64; 3]) -> [f64; 3] {
        [value[0].ceil(), value[1].ceil(), value[2].ceil()]
    }

    /// Compute component-wise round.
    pub fn round(value: [f64; 3]) -> [f64; 3] {
        [value[0].round(), value[1].round(), value[2].round()]
    }

    /// Compute component-wise sign matching UE FVector::GetSignVector (0 -> +1).
    pub fn sign(value: [f64; 3]) -> [f64; 3] {
        [
            if value[0] < 0.0 { -1.0 } else { 1.0 },
            if value[1] < 0.0 { -1.0 } else { 1.0 },
            if value[2] < 0.0 { -1.0 } else { 1.0 },
        ]
    }

    /// Clamp Value component-wise between Minimum and Maximum.
    pub fn clamp(value: [f64; 3], min: [f64; 3], max: [f64; 3]) -> [f64; 3] {
        [
            value[0].clamp(min[0], max[0]),
            value[1].clamp(min[1], max[1]),
            value[2].clamp(min[2], max[2]),
        ]
    }

    /// Linearly interpolate between A and B at T.
    pub fn lerp(a: [f64; 3], b: [f64; 3], t: f32) -> [f64; 3] {
        math_lib::vec3_lerp(a, b, f64::from(t))
    }

    /// Remap Value component-wise from source range into target range.
    pub fn remap(
        value: [f64; 3],
        source_min: [f64; 3],
        source_max: [f64; 3],
        target_min: [f64; 3],
        target_max: [f64; 3],
        clamp: bool,
        log: Option<&mut FRigVMLog>,
    ) -> [f64; 3] {
        let eq_x = (source_min[0] - source_max[0]).abs() <= KINDA_SMALL_NUMBER;
        let eq_y = (source_min[1] - source_max[1]).abs() <= KINDA_SMALL_NUMBER;
        let eq_z = (source_min[2] - source_max[2]).abs() <= KINDA_SMALL_NUMBER;
        let mut ratio = if eq_x || eq_y || eq_z {
            if let Some(vm_log) = log {
                for (eq, axis) in [(eq_x, "X"), (eq_y, "Y"), (eq_z, "Z")] {
                    if eq {
                        vm_log.report(
                            FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                            "MathVectorRemap",
                            0,
                            &format!("The source minimum and maximum {axis} are the same."),
                        );
                    }
                }
            }
            [0.0; 3]
        } else {
            [
                (value[0] - source_min[0]) / (source_max[0] - source_min[0]),
                (value[1] - source_min[1]) / (source_max[1] - source_min[1]),
                (value[2] - source_min[2]) / (source_max[2] - source_min[2]),
            ]
        };
        if clamp {
            for r in &mut ratio {
                *r = r.clamp(0.0, 1.0);
            }
        }
        [
            target_min[0] + (target_max[0] - target_min[0]) * ratio[0],
            target_min[1] + (target_max[1] - target_min[1]) * ratio[1],
            target_min[2] + (target_max[2] - target_min[2]) * ratio[2],
        ]
    }

    /// Return exact equality A == B.
    pub fn equals(a: [f64; 3], b: [f64; 3]) -> bool {
        a == b
    }

    /// Return exact inequality A != B.
    pub fn not_equals(a: [f64; 3], b: [f64; 3]) -> bool {
        a != b
    }

    /// Return true when all components of Value are within max(Tolerance, SMALL_NUMBER) of 0.
    pub fn is_nearly_zero(value: [f64; 3], tolerance: f32, log: Option<&mut FRigVMLog>) -> bool {
        if tolerance < 0.0
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "MathVectorIsNearlyZero",
                0,
                "Tolerance is below zero",
            );
        }
        is_vec_nearly_zero(value, f64::from(tolerance).max(SMALL_NUMBER))
    }

    /// Return true when |A - B| is component-wise within max(Tolerance, SMALL_NUMBER).
    pub fn is_nearly_equal(
        a: [f64; 3],
        b: [f64; 3],
        tolerance: f32,
        log: Option<&mut FRigVMLog>,
    ) -> bool {
        if tolerance < 0.0
            && let Some(vm_log) = log
        {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "MathVectorIsNearlyEqual",
                0,
                "Tolerance is below zero",
            );
        }
        is_vec_nearly_zero(
            math_lib::vec3_sub(a, b),
            f64::from(tolerance).max(SMALL_NUMBER),
        )
    }

    /// Select IfTrue or IfFalse based on Condition.
    pub fn select_bool(condition: bool, if_true: [f64; 3], if_false: [f64; 3]) -> [f64; 3] {
        if condition { if_true } else { if_false }
    }

    /// Convert radians to degrees component-wise.
    pub fn deg(value: [f64; 3]) -> [f64; 3] {
        [
            value[0].to_degrees(),
            value[1].to_degrees(),
            value[2].to_degrees(),
        ]
    }

    /// Convert degrees to radians component-wise.
    pub fn rad(value: [f64; 3]) -> [f64; 3] {
        [
            value[0].to_radians(),
            value[1].to_radians(),
            value[2].to_radians(),
        ]
    }

    /// Return squared Euclidean length of Value.
    pub fn length_squared(value: [f64; 3]) -> f32 {
        math_lib::vec3_dot(value, value) as f32
    }

    /// Return Euclidean length of Value.
    pub fn length(value: [f64; 3]) -> f32 {
        math_lib::vec3_len(value) as f32
    }

    /// Return Euclidean distance between A and B.
    pub fn distance(a: [f64; 3], b: [f64; 3]) -> f32 {
        math_lib::vec3_len(math_lib::vec3_sub(a, b)) as f32
    }

    /// Compute cross product A x B.
    pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_cross(a, b)
    }

    /// Compute dot product A . B.
    pub fn dot(a: [f64; 3], b: [f64; 3]) -> f32 {
        math_lib::vec3_dot(a, b) as f32
    }

    /// Return unit vector along Value, warning and returning zero when nearly zero.
    pub fn unit(value: [f64; 3], log: Option<&mut FRigVMLog>) -> [f64; 3] {
        if is_vec_nearly_zero(value, KINDA_SMALL_NUMBER) {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathVectorUnit",
                    0,
                    "Value is nearly zero",
                );
            }
            return [0.0; 3];
        }
        math_lib::vec3_scale(value, 1.0 / math_lib::vec3_len(value))
    }

    /// Rescale Value to have Euclidean length Length.
    pub fn set_length(value: [f64; 3], length: f32, log: Option<&mut FRigVMLog>) -> [f64; 3] {
        let u = Self::unit(value, log);
        math_lib::vec3_scale(u, f64::from(length))
    }

    /// Clamp Euclidean length of Value between MinimumLength and MaximumLength.
    pub fn clamp_length(
        value: [f64; 3],
        min_len: f32,
        max_len: f32,
        log: Option<&mut FRigVMLog>,
    ) -> [f64; 3] {
        if is_vec_nearly_zero(value, KINDA_SMALL_NUMBER) {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathVectorClampLength",
                    0,
                    "Value is nearly zero",
                );
            }
            return [0.0; 3];
        }
        let len = math_lib::vec3_len(value) as f32;
        math_lib::vec3_scale(value, f64::from(len.clamp(min_len, max_len) / len))
    }

    /// Mirror Value across Normal plane matching FVector::MirrorByVector.
    pub fn mirror(value: [f64; 3], normal: [f64; 3], log: Option<&mut FRigVMLog>) -> [f64; 3] {
        if is_vec_nearly_zero(normal, KINDA_SMALL_NUMBER) {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathVectorMirror",
                    0,
                    "Normal is nearly zero",
                );
            }
            return [0.0; 3];
        }
        let n = math_lib::vec3_safe_normal(normal);
        let d = 2.0 * math_lib::vec3_dot(value, n);
        math_lib::vec3_sub(value, math_lib::vec3_scale(n, d))
    }

    /// Compute unsigned angle in radians between A and B.
    pub fn angle(a: [f64; 3], b: [f64; 3], log: Option<&mut FRigVMLog>) -> f32 {
        if is_vec_nearly_zero(a, KINDA_SMALL_NUMBER) || is_vec_nearly_zero(b, KINDA_SMALL_NUMBER) {
            if let Some(vm_log) = log {
                if is_vec_nearly_zero(a, KINDA_SMALL_NUMBER) {
                    vm_log.report(
                        FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                        "MathVectorAngle",
                        0,
                        "A is nearly zero",
                    );
                }
                if is_vec_nearly_zero(b, KINDA_SMALL_NUMBER) {
                    vm_log.report(
                        FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                        "MathVectorAngle",
                        0,
                        "B is nearly zero",
                    );
                }
            }
            return 0.0;
        }
        FRigVMMathLibrary::angle_between(a, b)
    }

    /// Return true when non-zero vectors A and B are parallel matching FVector::Parallel.
    pub fn parallel(a: [f64; 3], b: [f64; 3], log: Option<&mut FRigVMLog>) -> bool {
        if is_vec_nearly_zero(a, KINDA_SMALL_NUMBER) || is_vec_nearly_zero(b, KINDA_SMALL_NUMBER) {
            let _ = Self::angle(a, b, log);
            return false;
        }
        let na = math_lib::vec3_safe_normal(a);
        let nb = math_lib::vec3_safe_normal(b);
        math_lib::vec3_dot(na, nb).abs() >= 1.0 - 0.000_01
    }

    /// Return true when non-zero vectors A and B are orthogonal matching FVector::Orthogonal.
    pub fn orthogonal(a: [f64; 3], b: [f64; 3], log: Option<&mut FRigVMLog>) -> bool {
        if is_vec_nearly_zero(a, KINDA_SMALL_NUMBER) || is_vec_nearly_zero(b, KINDA_SMALL_NUMBER) {
            let _ = Self::angle(a, b, log);
            return false;
        }
        let na = math_lib::vec3_safe_normal(a);
        let nb = math_lib::vec3_safe_normal(b);
        math_lib::vec3_dot(na, nb).abs() <= 0.000_01
    }

    /// Evaluate a four-point cubic Bezier curve and tangent at T.
    pub fn bezier_four_point(bezier: &FRigVMFourPointBezier, t: f32) -> ([f64; 3], [f64; 3]) {
        FRigVMMathLibrary::four_point_bezier(bezier, t)
    }

    /// Clamp Value spatially inside Space.
    pub fn clamp_spatially(
        value: [f64; 3],
        axis: ERigVMAxis,
        mode: ERigVMClampSpatialMode,
        minimum: f32,
        maximum: f32,
        space: FTransform,
    ) -> [f64; 3] {
        FRigVMMathLibrary::clamp_spatially(value, axis, mode, minimum, maximum, space)
    }

    /// Intersect ray (Start, Direction) with plane (PlanePoint, PlaneNormal).
    pub fn intersect_plane(
        start: [f64; 3],
        direction: [f64; 3],
        plane_point: [f64; 3],
        plane_normal: [f64; 3],
    ) -> ([f64; 3], f32) {
        let mut n = math_lib::vec3_safe_normal(plane_normal);
        if math_lib::vec3_len(n) <= SMALL_NUMBER {
            n = [0.0, 0.0, 1.0];
        }
        let denom = math_lib::vec3_dot(n, direction);
        if denom.abs() <= SMALL_NUMBER {
            return ([0.0; 3], 0.0);
        }
        let t = math_lib::vec3_dot(math_lib::vec3_sub(plane_point, start), n) / denom;
        let hit = math_lib::vec3_add(start, math_lib::vec3_scale(direction, t));
        let dist = math_lib::vec3_len(math_lib::vec3_sub(start, hit)) as f32;
        (hit, dist)
    }

    /// Project Point onto plane (PlanePoint, PlaneNormal) and return (ClosestPoint, SignedDistance).
    pub fn distance_to_plane(
        point: [f64; 3],
        plane_point: [f64; 3],
        plane_normal: [f64; 3],
    ) -> ([f64; 3], f32) {
        let n = math_lib::vec3_safe_normal(plane_normal);
        if math_lib::vec3_len(n) <= SMALL_NUMBER {
            return ([0.0; 3], 0.0);
        }
        let signed = math_lib::vec3_dot(math_lib::vec3_sub(point, plane_point), n);
        let closest = math_lib::vec3_sub(point, math_lib::vec3_scale(n, signed));
        (closest, signed as f32)
    }

    /// Compute Local = Global - Parent.
    pub fn make_relative(global: [f64; 3], parent: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_sub(global, parent)
    }

    /// Compute Global = Parent + Local.
    pub fn make_absolute(local: [f64; 3], parent: [f64; 3]) -> [f64; 3] {
        math_lib::vec3_add(parent, local)
    }

    /// Mirror a position relative to CentralTransform.
    pub fn mirror_transform(
        value: [f64; 3],
        mirror_axis: ERigVMAxis,
        axis_to_flip: ERigVMAxis,
        central_transform: &FTransform,
    ) -> [f64; 3] {
        let mut xform = FTransform::identity();
        xform.translation = value;
        FRigVMFunctionMathTransformOps::mirror_transform(
            &xform,
            mirror_axis,
            axis_to_flip,
            central_transform,
        )
        .translation
    }

    /// Sum all 3D vectors in Array.
    pub fn array_sum(array: &[[f64; 3]]) -> [f64; 3] {
        array.iter().copied().fold([0.0; 3], math_lib::vec3_add)
    }

    /// Average all 3D vectors in Array, warning when empty.
    pub fn array_average(array: &[[f64; 3]], log: Option<&mut FRigVMLog>) -> [f64; 3] {
        if array.is_empty() {
            if let Some(vm_log) = log {
                vm_log.report(
                    FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                    "MathVectorArrayAverage",
                    0,
                    "Array is empty",
                );
            }
            return [0.0; 3];
        }
        math_lib::vec3_scale(Self::array_sum(array), 1.0 / array.len() as f64)
    }
}
