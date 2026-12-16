use crate::containment_queries3::{FCapsule3d, FHalfspace3d, FSphere3d};
use crate::math_util::FMathd;
use crate::oriented_box_types::FOrientedBox3d;

/// Test whether `halfspace` intersects `sphere` matching UE 6 TestIntersection(THalfspace3, TSphere3).
pub fn test_halfspace_sphere_intersection(halfspace: &FHalfspace3d, sphere: &FSphere3d) -> bool {
    let signed_dist = FMathd::dot3(halfspace.normal, sphere.center) - halfspace.constant;
    signed_dist + sphere.radius >= 0.0
}

/// Test whether `halfspace` intersects `capsule` matching UE 6 TestIntersection(THalfspace3, TCapsule3).
pub fn test_halfspace_capsule_intersection(halfspace: &FHalfspace3d, capsule: &FCapsule3d) -> bool {
    let d0 = FMathd::dot3(halfspace.normal, capsule.p0) - halfspace.constant;
    let d1 = FMathd::dot3(halfspace.normal, capsule.p1) - halfspace.constant;
    d0.max(d1) + capsule.radius >= 0.0
}

/// Test whether `halfspace` intersects oriented `box3` matching UE 6 TestIntersection(THalfspace3, TOrientedBox3).
pub fn test_halfspace_box_intersection(halfspace: &FHalfspace3d, box3: &FOrientedBox3d) -> bool {
    let r = box3.extents[0] * FMathd::dot3(halfspace.normal, box3.frame.axis_x).abs()
        + box3.extents[1] * FMathd::dot3(halfspace.normal, box3.frame.axis_y).abs()
        + box3.extents[2] * FMathd::dot3(halfspace.normal, box3.frame.axis_z).abs();
    let d = FMathd::dot3(halfspace.normal, box3.frame.origin) - halfspace.constant;
    d + r >= 0.0
}

/// Moller-Trumbore ray-triangle intersection returning `(t, u, v)` for forward hits (`t >= 0`).
pub fn ray_triangle_intersection(
    origin: [f64; 3],
    direction: [f64; 3],
    v0: [f64; 3],
    v1: [f64; 3],
    v2: [f64; 3],
) -> Option<(f64, f64, f64)> {
    let e1 = FMathd::sub3(v1, v0);
    let e2 = FMathd::sub3(v2, v0);
    let h = FMathd::cross3(direction, e2);
    let det = FMathd::dot3(e1, h);
    if det.abs() <= 1.0e-12 {
        return None;
    }
    let inv_det = 1.0 / det;
    let s = FMathd::sub3(origin, v0);
    let u = inv_det * FMathd::dot3(s, h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = FMathd::cross3(s, e1);
    let v = inv_det * FMathd::dot3(direction, q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = inv_det * FMathd::dot3(e2, q);
    (t >= 0.0).then_some((t, u, v))
}
