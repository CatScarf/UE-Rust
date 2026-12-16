use crate::math_util::FMathd;
use crate::oriented_box_types::FOrientedBox3d;

/// 3D sphere primitive matching UE 6 FSphere3d.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FSphere3d {
    pub center: [f64; 3],
    pub radius: f64,
}

/// 3D capsule primitive defined by segment `(a, b)` and `radius` matching UE 6 FCapsule3d.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FCapsule3d {
    pub p0: [f64; 3],
    pub p1: [f64; 3],
    pub radius: f64,
}

/// 3D halfspace `dot(normal, x) >= constant` matching UE 6 FHalfspace3d.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FHalfspace3d {
    pub normal: [f64; 3],
    pub constant: f64,
}

impl Default for FHalfspace3d {
    /// Initialize with `+Z` normal passing through the origin.
    fn default() -> Self {
        Self {
            normal: [0.0, 0.0, 1.0],
            constant: 0.0,
        }
    }
}

/// Test whether `outer` box completely contains `inner` box matching UE 6 ContainmentQueries3.
pub fn box_contains_box(outer: &FOrientedBox3d, inner: &FOrientedBox3d) -> bool {
    inner.corners().iter().all(|&c| outer.contains(c))
}

/// Test whether `outer` box completely contains `sphere`.
pub fn box_contains_sphere(outer: &FOrientedBox3d, sphere: &FSphere3d) -> bool {
    let local = outer.frame.to_frame_point(sphere.center);
    local[0].abs() + sphere.radius <= outer.extents[0]
        && local[1].abs() + sphere.radius <= outer.extents[1]
        && local[2].abs() + sphere.radius <= outer.extents[2]
}

/// Test whether `outer` box completely contains `capsule`.
pub fn box_contains_capsule(outer: &FOrientedBox3d, capsule: &FCapsule3d) -> bool {
    box_contains_sphere(
        outer,
        &FSphere3d {
            center: capsule.p0,
            radius: capsule.radius,
        },
    ) && box_contains_sphere(
        outer,
        &FSphere3d {
            center: capsule.p1,
            radius: capsule.radius,
        },
    )
}

/// Test whether `sphere` contains `point`.
pub fn sphere_contains_point(sphere: &FSphere3d, point: [f64; 3]) -> bool {
    FMathd::dist_sq3(sphere.center, point) <= sphere.radius * sphere.radius
}

/// Test whether `halfspace` contains `sphere`.
pub fn halfspace_contains_sphere(halfspace: &FHalfspace3d, sphere: &FSphere3d) -> bool {
    FMathd::dot3(halfspace.normal, sphere.center) - sphere.radius >= halfspace.constant
}
