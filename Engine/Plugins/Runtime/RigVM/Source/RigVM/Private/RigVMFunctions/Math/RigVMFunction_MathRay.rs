use crate::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

/// 3D geometric ray matching UE 6 FRay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMRay {
    pub origin: [f64; 3],
    pub direction: [f64; 3],
}

impl Default for FRigVMRay {
    /// Construct a default ray along +X from the origin.
    fn default() -> Self {
        Self {
            origin: [0.0; 3],
            direction: [1.0, 0.0, 0.0],
        }
    }
}

impl FRigVMRay {
    /// Evaluate point along ray at parameter t: Origin + t * Direction.
    pub fn point_at(&self, t: f64) -> [f64; 3] {
        math_lib::vec3_add(self.origin, math_lib::vec3_scale(self.direction, t))
    }

    /// Compute the closest parameter t along this ray for a 3D point.
    pub fn get_parameter(&self, point: [f64; 3]) -> f64 {
        math_lib::vec3_dot(math_lib::vec3_sub(point, self.origin), self.direction)
    }
}

/// Ray intersection and transform nodes matching UE 6 RigVMFunction_MathRay.
pub struct FRigVMFunctionMathRayOps;

impl FRigVMFunctionMathRayOps {
    /// Find closest midpoint, separation distance, and ray parameters between two rays.
    pub fn intersect_ray(a: &FRigVMRay, b: &FRigVMRay) -> ([f64; 3], f32, f32, f32) {
        let dir_a = math_lib::vec3_scale(a.direction, 10_000.0);
        let dir_b = math_lib::vec3_scale(b.direction, 10_000.0);
        let (closest_a, closest_b) = segment_closest_points(
            math_lib::vec3_sub(a.origin, dir_a),
            math_lib::vec3_add(a.origin, dir_a),
            math_lib::vec3_sub(b.origin, dir_b),
            math_lib::vec3_add(b.origin, dir_b),
        );
        let result = math_lib::vec3_scale(math_lib::vec3_add(closest_a, closest_b), 0.5);
        let diff = math_lib::vec3_sub(closest_a, closest_b);
        let dist = if math_lib::vec3_len(diff) <= 1.0e-4 {
            0.0
        } else {
            math_lib::vec3_len(diff) as f32
        };
        let ratio_a = a.get_parameter(closest_a) as f32;
        let ratio_b = b.get_parameter(closest_b) as f32;
        (result, dist, ratio_a, ratio_b)
    }

    /// Intersect a ray against a plane defined by PlanePoint and PlaneNormal.
    pub fn intersect_plane(
        ray: &FRigVMRay,
        plane_point: [f64; 3],
        plane_normal: [f64; 3],
    ) -> ([f64; 3], f32, f32) {
        let mut n = math_lib::vec3_safe_normal(plane_normal);
        if math_lib::vec3_len(n) <= 1.0e-8 {
            n = [0.0, 0.0, 1.0];
        }
        let denom = math_lib::vec3_dot(n, ray.direction);
        if denom.abs() <= 1.0e-8 {
            return ([0.0; 3], 0.0, 0.0);
        }
        let ratio = math_lib::vec3_dot(math_lib::vec3_sub(plane_point, ray.origin), n) / denom;
        let result = ray.point_at(ratio);
        let diff = math_lib::vec3_sub(ray.origin, result);
        let distance = if math_lib::vec3_len(diff) <= 1.0e-4 {
            0.0
        } else {
            math_lib::vec3_len(diff) as f32
        };
        (result, distance, ratio as f32)
    }

    /// Evaluate Ray.PointAt(Ratio).
    pub fn get_at(ray: &FRigVMRay, ratio: f32) -> [f64; 3] {
        ray.point_at(f64::from(ratio))
    }

    /// Transform a ray's origin and direction by Transform.
    pub fn transform_ray(ray: &FRigVMRay, xform: &FTransform) -> FRigVMRay {
        FRigVMRay {
            origin: math_lib::transform_position(xform, ray.origin),
            direction: math_lib::quat_rotate_vector(
                xform.rotation,
                math_lib::vec3_mul(ray.direction, xform.scale),
            ),
        }
    }
}

/// Compute closest points between two 3D line segments [a1, a2] and [b1, b2].
fn segment_closest_points(
    a1: [f64; 3],
    a2: [f64; 3],
    b1: [f64; 3],
    b2: [f64; 3],
) -> ([f64; 3], [f64; 3]) {
    let s1 = math_lib::vec3_sub(a2, a1);
    let s2 = math_lib::vec3_sub(b2, b1);
    let r = math_lib::vec3_sub(a1, b1);
    let a = math_lib::vec3_dot(s1, s1);
    let e = math_lib::vec3_dot(s2, s2);
    let f = math_lib::vec3_dot(s2, r);
    let eps = 1.0e-8;
    let (s, t) = if a <= eps && e <= eps {
        (0.0, 0.0)
    } else if a <= eps {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = math_lib::vec3_dot(s1, r);
        if e <= eps {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = math_lib::vec3_dot(s1, s2);
            let denom = a * e - b * b;
            let mut s_val = if denom != 0.0 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t_val = (b * s_val + f) / e;
            if t_val < 0.0 {
                t_val = 0.0;
                s_val = (-c / a).clamp(0.0, 1.0);
            } else if t_val > 1.0 {
                t_val = 1.0;
                s_val = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s_val, t_val)
        }
    };
    (
        math_lib::vec3_add(a1, math_lib::vec3_scale(s1, s)),
        math_lib::vec3_add(b1, math_lib::vec3_scale(s2, t)),
    )
}
