use ue_core::transform::FTransform;

use crate::FCapsule;
use crate::box3::FImplicitBox3;
use crate::collision_one_shot_manifolds::{FCollisionShape, collide};
use crate::contact_point::{FContactPoint, contact_point_from_manifold};

/// Generate a capsule-convex contact point in shape-local coordinates.
pub fn capsule_convex_contact_point(
    capsule: &FCapsule,
    capsule_transform: &FTransform,
    convex: &FImplicitBox3,
    convex_transform: &FTransform,
) -> FContactPoint {
    let capsule_shape = FCollisionShape::Capsule(*capsule);
    let convex_shape = match FCollisionShape::box_shape(convex.extent) {
        Ok(shape) => shape,
        Err(_) => return FContactPoint::default(),
    };
    match collide(
        &capsule_shape,
        capsule_transform,
        &convex_shape,
        convex_transform,
    ) {
        Ok(Some(manifold)) => {
            contact_point_from_manifold(&manifold, capsule_transform, convex_transform)
        }
        _ => FContactPoint::default(),
    }
}
