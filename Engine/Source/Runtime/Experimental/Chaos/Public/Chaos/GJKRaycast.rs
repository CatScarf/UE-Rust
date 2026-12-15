use ue_core::transform::{FTransform, FVector};

use crate::collision_one_shot_manifolds::FCollisionShape;
use crate::geometry_queries::sweep_query;

/// Cast a ray against a convex shape and return impact time, location and normal.
pub fn gjk_raycast(
    shape_a: &FCollisionShape,
    start_transform: &FTransform,
    shape_b: &FCollisionShape,
    shape_b_transform: &FTransform,
    ray_direction: FVector,
    ray_length: f64,
    thickness: f64,
) -> Result<Option<(f64, FVector, FVector)>, String> {
    if !ray_length.is_finite() || ray_length <= 0. {
        return Err(format!("Invalid GJK raycast length {ray_length}"));
    }
    sweep_query(
        shape_a,
        start_transform,
        shape_b,
        shape_b_transform,
        ray_direction,
        ray_length,
        thickness,
    )
}
