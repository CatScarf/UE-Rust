use ue_core::transform::FVector;

use crate::box3::FImplicitBox3;
use crate::collision_one_shot_manifolds::{FContactPoint, FContactPointManifold};

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Cross product of two vectors.
fn cross(left: FVector, right: FVector) -> FVector {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

/// Check whether a point projected onto the triangle plane is inside the triangle.
fn point_in_triangle(point: FVector, triangle: &[FVector; 3]) -> bool {
    let edge0: FVector = std::array::from_fn(|axis| triangle[1][axis] - triangle[0][axis]);
    let edge1: FVector = std::array::from_fn(|axis| triangle[2][axis] - triangle[0][axis]);
    let relative: FVector = std::array::from_fn(|axis| point[axis] - triangle[0][axis]);
    let d00 = dot(edge0, edge0);
    let d01 = dot(edge0, edge1);
    let d11 = dot(edge1, edge1);
    let d20 = dot(relative, edge0);
    let d21 = dot(relative, edge1);
    let denominator = d00 * d11 - d01 * d01;
    if denominator.abs() <= 1e-18 {
        return false;
    }
    let v = (d11 * d20 - d01 * d21) / denominator;
    let w = (d00 * d21 - d01 * d20) / denominator;
    let u = 1. - v - w;
    u >= 0. && v >= 0. && w >= 0.
}

/// Generate a convex box-triangle one-shot manifold from box vertices.
pub fn construct_convex_triangle_one_shot_manifold2(
    convex: &FImplicitBox3,
    triangle: &[FVector; 3],
    cull_distance: f64,
    out_contact_points: &mut FContactPointManifold,
) {
    out_contact_points.normal = [0.; 3];
    out_contact_points.points.clear();
    let edge0: FVector = std::array::from_fn(|axis| triangle[1][axis] - triangle[0][axis]);
    let edge1: FVector = std::array::from_fn(|axis| triangle[2][axis] - triangle[0][axis]);
    let normal_raw = cross(edge0, edge1);
    let normal_length = normal_raw[0].hypot(normal_raw[1]).hypot(normal_raw[2]);
    if normal_length <= 1e-12 {
        return;
    }
    let normal = normal_raw.map(|value| value / normal_length);
    let mut deepest: Option<(f64, FVector)> = None;
    for vertex in convex.vertices() {
        let relative: FVector = std::array::from_fn(|axis| vertex[axis] - triangle[0][axis]);
        let signed_distance = dot(relative, normal);
        if signed_distance > cull_distance {
            continue;
        }
        let projected: FVector =
            std::array::from_fn(|axis| vertex[axis] - normal[axis] * signed_distance);
        if !point_in_triangle(projected, triangle) {
            continue;
        }
        if deepest.is_none_or(|(best, _)| signed_distance < best) {
            deepest = Some((signed_distance, projected));
        }
    }
    let Some((separation, location)) = deepest else {
        return;
    };
    out_contact_points.normal = normal;
    out_contact_points.points.push(FContactPoint {
        location,
        separation,
    });
}
