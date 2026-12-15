use ue_core::transform::{FQuat, FTransform, FVector};

use crate::particle_handle::FPBDRigidParticle;
use crate::pbd_joint_constraints::FPBDJointSettings;

/// Dot product of two vectors.
pub(crate) fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Subtract two vectors component-wise.
pub(crate) fn subtract(left: FVector, right: FVector) -> FVector {
    std::array::from_fn(|axis| left[axis] - right[axis])
}

/// Compute a vector magnitude.
pub(crate) fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Multiply a 3x3 matrix by a vector.
pub(crate) fn matrix_vector(matrix: [[f64; 3]; 3], vector: FVector) -> FVector {
    std::array::from_fn(|row| {
        matrix[row][0] * vector[0] + matrix[row][1] * vector[1] + matrix[row][2] * vector[2]
    })
}

/// Validate and normalize a quaternion before storing it.
pub(crate) fn normalize_quaternion(rotation: FQuat) -> Result<FQuat, String> {
    if !rotation.0.iter().all(|value| value.is_finite()) {
        return Err(format!("Invalid rotation quaternion {:?}", rotation.0));
    }
    let norm = rotation
        .0
        .iter()
        .map(|value| value * value)
        .sum::<f64>()
        .sqrt();
    if !norm.is_finite() || norm <= f64::EPSILON {
        return Err(format!("Degenerate rotation quaternion {:?}", rotation.0));
    }
    Ok(FQuat(rotation.0.map(|value| value / norm)))
}

/// Build a rotation quaternion from an axis and angle.
pub(crate) fn quaternion_from_axis_angle(axis: FVector, angle: f64) -> FQuat {
    let length = magnitude(axis);
    if !length.is_finite() || length <= f64::EPSILON || angle == 0. {
        return FQuat([0., 0., 0., 1.]);
    }
    let half = angle * 0.5;
    let sine = half.sin();
    let scale = sine / length;
    FQuat([
        axis[0] * scale,
        axis[1] * scale,
        axis[2] * scale,
        half.cos(),
    ])
}

/// Compute the signed twist angle about the joint X axis.
pub(crate) fn twist_angle(rotation: FQuat) -> f64 {
    let [x, _, _, w] = rotation.0;
    let norm = x.hypot(w);
    if norm <= 1e-12 {
        return 0.;
    }
    (2. * x.atan2(w)).clamp(-std::f64::consts::PI, std::f64::consts::PI)
}

/// Compute signed swing2 (Y) and swing1 (Z) angles after removing twist.
pub(crate) fn swing_angles(rotation: FQuat) -> (f64, f64) {
    let normalized = normalize_quaternion(rotation).unwrap_or(FQuat([0., 0., 0., 1.]));
    let values = normalized.0;
    let twist_raw = [values[0], 0., 0., values[3]];
    let twist_length = twist_raw[0].hypot(twist_raw[3]);
    if twist_length <= 1e-12 {
        return (0., 0.);
    }
    let twist = FQuat(twist_raw.map(|value| value / twist_length));
    let swing = twist.inverse().compose(normalized);
    let angle = 2. * swing.0[3].clamp(-1., 1.).acos();
    let axis = [0., swing.0[1], swing.0[2]];
    let length = magnitude(axis);
    if length <= 1e-12 || angle <= 1e-12 {
        return (0., 0.);
    }
    let unit = axis.map(|value| value / length);
    (angle * unit[1], angle * unit[2])
}

/// Compose one particle transform with a joint connector transform.
pub(crate) fn connector_transform(
    particle: &FPBDRigidParticle,
    connector: &FTransform,
) -> FTransform {
    particle.transform().child(*connector, [false; 3])
}

/// Compute the world-space connector transforms for a joint pair.
pub(crate) fn connector_transforms(
    particle0: &FPBDRigidParticle,
    particle1: &FPBDRigidParticle,
    settings: &FPBDJointSettings,
) -> (FTransform, FTransform) {
    (
        connector_transform(particle0, &settings.connector_transforms[0]),
        connector_transform(particle1, &settings.connector_transforms[1]),
    )
}

/// Project one inverse inertia tensor onto a unit axis.
pub(crate) fn inverse_inertia_along(inverse_inertia: [[f64; 3]; 3], axis: FVector) -> f64 {
    dot(axis, matrix_vector(inverse_inertia, axis))
}

/// Apply a world-space delta rotation to one particle.
pub(crate) fn rotate_particle_world(
    particle: &mut FPBDRigidParticle,
    axis: FVector,
    angle: f64,
) -> Result<(), String> {
    if !particle.is_dynamic() || angle == 0. {
        return Ok(());
    }
    let delta = quaternion_from_axis_angle(axis, angle);
    let composed = delta.compose(particle.rotation);
    particle.rotation = normalize_quaternion(composed)
        .map_err(|error| format!("Failed to rotate joint particle: {error}"))?;
    Ok(())
}
