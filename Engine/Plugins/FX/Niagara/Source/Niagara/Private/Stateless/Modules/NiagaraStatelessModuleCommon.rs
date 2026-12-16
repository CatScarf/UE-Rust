use std::f32::consts::PI;

/// System scale build data marker matching `FNiagaraStatelessSystemScaleBuildData`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraStatelessSystemScaleBuildData;

impl FNiagaraStatelessSystemScaleBuildData {
    /// Return struct name matching `StaticStruct()->GetFName()`.
    pub fn get_name() -> &'static str {
        "NiagaraStatelessSystemScaleBuildData"
    }
}

/// Physics build data marker matching `NiagaraStateless::FPhysicsBuildData`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FStatelessPhysicsBuildData;

impl FStatelessPhysicsBuildData {
    /// Return struct name matching `FName("FPhysicsBuildData")`.
    pub fn get_name() -> &'static str {
        "FPhysicsBuildData"
    }
}

/// Convert a direction vector to a unit quaternion rotating `+Z` onto `direction` (`NiagaraStateless::DirectionToQuat`).
pub fn direction_to_quat(direction: [f32; 3]) -> [f32; 4] {
    let len_sq =
        direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2];
    let dir = if len_sq > 1.0e-8 {
        let inv = len_sq.sqrt().recip();
        [direction[0] * inv, direction[1] * inv, direction[2] * inv]
    } else {
        [0.0, 0.0, 1.0]
    };

    // Forward = ZAxisVector = (0, 0, 1)
    let dot = dir[2].clamp(-1.0, 1.0);
    if dot < -0.99999 {
        // Rotate by PI around Y axis: (sin(PI/2)*Y, cos(PI/2)) = (0, 1, 0, 0)
        let half = 0.5 * PI;
        return [0.0, half.sin(), 0.0, half.cos()];
    }

    // Cross((0, 0, 1), dir) = (-dir.y, dir.x, 0)
    let axis = [-dir[1], dir[0], 0.0];
    let axis_len = (axis[0] * axis[0] + axis[1] * axis[1]).sqrt();
    if axis_len <= 1.0e-6 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv_axis = axis_len.recip();
    let half_angle = 0.5 * dot.acos();
    let (s, c) = half_angle.sin_cos();
    let q = [axis[0] * inv_axis * s, axis[1] * inv_axis * s, 0.0, c];
    let q_len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if q_len > 1.0e-8 {
        [q[0] / q_len, q[1] / q_len, q[2] / q_len, q[3] / q_len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}
