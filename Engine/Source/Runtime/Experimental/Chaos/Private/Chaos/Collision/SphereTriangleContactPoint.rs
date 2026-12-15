use ue_core::transform::FVector;

use crate::collision_one_shot_manifolds::{FContactPoint, FContactPointManifold};
use crate::sphere::TSphere;

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Clamp the projection of a point onto a triangle to its three edges.
pub fn closest_point_on_triangle_to_point(
    point: FVector,
    a: FVector,
    b: FVector,
    c: FVector,
) -> FVector {
    let ab: FVector = std::array::from_fn(|axis| b[axis] - a[axis]);
    let ac: FVector = std::array::from_fn(|axis| c[axis] - a[axis]);
    let ap: FVector = std::array::from_fn(|axis| point[axis] - a[axis]);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp: FVector = std::array::from_fn(|axis| point[axis] - b[axis]);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        let v = d1 / (d1 - d3);
        return std::array::from_fn(|axis| a[axis] + ab[axis] * v);
    }
    let cp: FVector = std::array::from_fn(|axis| point[axis] - c[axis]);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        let w = d2 / (d2 - d6);
        return std::array::from_fn(|axis| a[axis] + ac[axis] * w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && (d4 - d3) >= 0. && (d5 - d6) >= 0. {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return std::array::from_fn(|axis| b[axis] + (c[axis] - b[axis]) * w);
    }
    let denominator = 1. / (va + vb + vc);
    let v = vb * denominator;
    let w = vc * denominator;
    let u = 1. - v - w;
    std::array::from_fn(|axis| a[axis] * u + b[axis] * v + c[axis] * w)
}

/// Clamp the projection of the origin onto a triangle to its three edges.
pub fn closest_point_on_triangle_to_origin(a: FVector, b: FVector, c: FVector) -> FVector {
    closest_point_on_triangle_to_point([0.; 3], a, b, c)
}

/// Generate a sphere-triangle one-shot manifold from the world-space triangle.
pub fn construct_sphere_triangle_one_shot_manifold(
    sphere: &TSphere,
    triangle: &[FVector; 3],
    cull_distance: f64,
    out_contact_points: &mut FContactPointManifold,
) {
    out_contact_points.normal = [0.; 3];
    out_contact_points.points.clear();
    let closest =
        closest_point_on_triangle_to_point(sphere.center, triangle[0], triangle[1], triangle[2]);
    let delta: FVector = std::array::from_fn(|axis| sphere.center[axis] - closest[axis]);
    let distance = delta[0].hypot(delta[1]).hypot(delta[2]);
    let separation = distance - sphere.radius;
    if separation > cull_distance {
        return;
    }
    let normal = if distance > 1e-12 {
        delta.map(|value| value / distance)
    } else {
        let edge0: FVector = std::array::from_fn(|axis| triangle[1][axis] - triangle[0][axis]);
        let edge1: FVector = std::array::from_fn(|axis| triangle[2][axis] - triangle[0][axis]);
        let cross = [
            edge0[1] * edge1[2] - edge0[2] * edge1[1],
            edge0[2] * edge1[0] - edge0[0] * edge1[2],
            edge0[0] * edge1[1] - edge0[1] * edge1[0],
        ];
        let length = cross[0].hypot(cross[1]).hypot(cross[2]);
        if length > 1e-12 {
            cross.map(|value| value / length)
        } else {
            [0., 0., 1.]
        }
    };
    out_contact_points.normal = normal;
    out_contact_points.points.push(FContactPoint {
        location: closest,
        separation,
    });
}
