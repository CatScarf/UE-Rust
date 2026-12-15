use ue_core::transform::FTransform;

use crate::box3::FImplicitBox3;
use crate::collision_one_shot_manifolds::{FCollisionShape, collide};
use crate::contact_point::{FContactPoint, contact_point_from_manifold};
use crate::sphere::TSphere;

/// Generate a sphere-convex contact point in shape-local coordinates.
pub fn sphere_convex_contact_point(
    sphere: &TSphere,
    sphere_transform: &FTransform,
    convex: &FImplicitBox3,
    convex_transform: &FTransform,
) -> FContactPoint {
    let sphere_shape = match FCollisionShape::sphere(sphere.radius) {
        Ok(shape) => shape,
        Err(_) => return FContactPoint::default(),
    };
    let convex_shape = match FCollisionShape::box_shape(convex.extent) {
        Ok(shape) => shape,
        Err(_) => return FContactPoint::default(),
    };
    let rotated_center = sphere_transform.rotation.rotate(sphere.center);
    let first_pose = FTransform {
        rotation: sphere_transform.rotation,
        translation: std::array::from_fn(|axis| {
            sphere_transform.translation[axis] + rotated_center[axis]
        }),
        scale: sphere_transform.scale,
    };
    match collide(&sphere_shape, &first_pose, &convex_shape, convex_transform) {
        Ok(Some(manifold)) => {
            contact_point_from_manifold(&manifold, sphere_transform, convex_transform)
        }
        _ => FContactPoint::default(),
    }
}
