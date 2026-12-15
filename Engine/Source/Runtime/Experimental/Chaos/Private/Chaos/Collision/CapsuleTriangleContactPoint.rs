use ue_core::transform::FVector;

use crate::FCapsule;
use crate::collision_one_shot_manifolds::{FContactPoint, FContactPointManifold};
use crate::sphere_triangle_contact_point::closest_point_on_triangle_to_point;

/// Generate a capsule-triangle one-shot manifold in the shared local frame.
pub fn construct_capsule_triangle_one_shot_manifold2(
    capsule: &FCapsule,
    triangle: &[FVector; 3],
    cull_distance: f64,
    out_contact_points: &mut FContactPointManifold,
) {
    out_contact_points.normal = [0.; 3];
    out_contact_points.points.clear();
    let (segment_start, segment_end) = capsule.segment();
    let mut best_distance = f64::INFINITY;
    let mut best_closest = [0.; 3];
    let mut best_sample = segment_start;
    for sample_index in 0..5 {
        let t = sample_index as f64 / 4.;
        let sample: FVector =
            std::array::from_fn(|axis| segment_start[axis] * (1. - t) + segment_end[axis] * t);
        let closest =
            closest_point_on_triangle_to_point(sample, triangle[0], triangle[1], triangle[2]);
        let delta: FVector = std::array::from_fn(|axis| sample[axis] - closest[axis]);
        let distance = delta[0].hypot(delta[1]).hypot(delta[2]);
        if distance < best_distance {
            best_distance = distance;
            best_closest = closest;
            best_sample = sample;
        }
    }
    let separation = best_distance - capsule.radius;
    if separation > cull_distance {
        return;
    }
    let delta: FVector = std::array::from_fn(|axis| best_sample[axis] - best_closest[axis]);
    let normal = if best_distance > 1e-12 {
        delta.map(|value| value / best_distance)
    } else {
        [0., 0., 1.]
    };
    out_contact_points.normal = normal;
    out_contact_points.points.push(FContactPoint {
        location: best_closest,
        separation,
    });
}
