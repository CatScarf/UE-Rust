use ue_core::transform::{FTransform, FVector};

use crate::collision_one_shot_manifolds::{FCollisionShape, FContactPoint};
use crate::geometry_queries::sweep_query;

/// Generate a swept contact point between two convex shapes and return its TOI.
pub fn generic_convex_convex_contact_point_swept(
    shape_a: &FCollisionShape,
    start_transform_a: &FTransform,
    shape_b: &FCollisionShape,
    start_transform_b: &FTransform,
    direction: FVector,
    length: f64,
    target_penetration: f64,
) -> Result<Option<(FContactPoint, f64)>, String> {
    if !target_penetration.is_finite() || target_penetration < 0. {
        return Err("Swept contact penetration must be non-negative".into());
    }
    let Some((time, location, _normal)) = sweep_query(
        shape_a,
        start_transform_a,
        shape_b,
        start_transform_b,
        direction,
        length,
        target_penetration,
    )?
    else {
        return Ok(None);
    };
    Ok(Some((
        FContactPoint {
            location,
            separation: -target_penetration,
        },
        time,
    )))
}
