use ue_core::transform::{FQuat, FTransform, FVector};

use crate::collision_one_shot_manifolds::{FCollisionShape, collide};

/// Minimum translation distance result of an overlap query.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FMTDInfo {
    pub normal: FVector,
    pub position: FVector,
    pub penetration: f64,
}

/// Test two collision shapes for overlap and return the deepest MTD information.
pub fn overlap_query(
    shape_a: &FCollisionShape,
    pose_a: &FTransform,
    shape_b: &FCollisionShape,
    pose_b: &FTransform,
    thickness: f64,
) -> Result<Option<FMTDInfo>, String> {
    if !thickness.is_finite() {
        return Err("Geometry query thickness must be finite".into());
    }
    let Some(manifold) = collide(shape_a, pose_a, shape_b, pose_b)? else {
        return Ok(None);
    };
    let Some(deepest) = manifold
        .points
        .iter()
        .min_by(|left, right| left.separation.total_cmp(&right.separation))
    else {
        return Ok(None);
    };
    if deepest.separation > thickness {
        return Ok(None);
    }
    Ok(Some(FMTDInfo {
        normal: manifold.normal,
        position: deepest.location,
        penetration: thickness - deepest.separation,
    }))
}

/// Sweep shape A along a direction against shape B and return impact data.
pub fn sweep_query(
    shape_a: &FCollisionShape,
    pose_a: &FTransform,
    shape_b: &FCollisionShape,
    pose_b: &FTransform,
    direction: FVector,
    length: f64,
    thickness: f64,
) -> Result<Option<(f64, FVector, FVector)>, String> {
    if !length.is_finite() || length <= 0. || !thickness.is_finite() {
        return Err("Sweep query length and thickness must be valid".into());
    }
    let direction_length = direction[0].hypot(direction[1]).hypot(direction[2]);
    if !direction_length.is_finite() || direction_length <= 1e-12 {
        return Err("Sweep query direction is degenerate".into());
    }
    let unit_direction = direction.map(|value| value / direction_length);
    let steps = 64usize;
    for step in 0..=steps {
        let time = step as f64 / steps as f64;
        let translation: FVector = std::array::from_fn(|axis| {
            pose_a.translation[axis] + unit_direction[axis] * length * time
        });
        let pose = FTransform {
            rotation: pose_a.rotation,
            translation,
            scale: pose_a.scale,
        };
        if let Some(mtd) = overlap_query(shape_a, &pose, shape_b, pose_b, thickness)? {
            return Ok(Some((time, mtd.position, mtd.normal)));
        }
    }
    Ok(None)
}

/// Compatibility helper to build a rigid transform with identity rotation and scale.
pub fn make_pose(translation: FVector) -> FTransform {
    FTransform {
        rotation: FQuat([0., 0., 0., 1.]),
        translation,
        scale: [1.; 3],
    }
}
