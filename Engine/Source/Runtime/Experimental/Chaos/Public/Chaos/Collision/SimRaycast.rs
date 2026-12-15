use ue_core::transform::{FTransform, FVector};

use crate::box3::FImplicitBox3;
use crate::sim_sweep::FSimSweepParticleHit;

/// Input for a simulation raycast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSimRaycastRay {
    pub start_pos: FVector,
    pub dir: FVector,
    pub length: f64,
}

/// Output type for a simulation raycast.
pub type FSimRaycastHit = FSimSweepParticleHit;

/// Cast a ray against an implicit box and update the closest hit record.
pub fn sim_raycast_implicit(
    ray: &FSimRaycastRay,
    implicit: &FImplicitBox3,
    implicit_transform: &FTransform,
    in_out_hit: &mut FSimRaycastHit,
) -> Result<bool, String> {
    let direction_length = ray.dir[0].hypot(ray.dir[1]).hypot(ray.dir[2]);
    if !direction_length.is_finite()
        || direction_length <= 1e-12
        || !ray.length.is_finite()
        || ray.length <= 0.
        || !ray.start_pos.iter().all(|value| value.is_finite())
    {
        return Err("Invalid simulation raycast input".into());
    }
    let direction = ray.dir.map(|value| value / direction_length);
    let offset: FVector =
        std::array::from_fn(|axis| ray.start_pos[axis] - implicit_transform.translation[axis]);
    let local_offset = implicit_transform.rotation.inverse().rotate(offset);
    let local_start: FVector =
        std::array::from_fn(|axis| local_offset[axis] - implicit.center[axis]);
    let local_direction = implicit_transform.rotation.inverse().rotate(direction);
    let mut t_near = f64::NEG_INFINITY;
    let mut t_far = f64::INFINITY;
    let mut hit_axis = 0usize;
    let mut hit_sign = 1.;
    for axis in 0..3 {
        let minimum = -implicit.extent[axis];
        let maximum = implicit.extent[axis];
        if local_direction[axis].abs() <= 1e-12 {
            if local_start[axis] < minimum || local_start[axis] > maximum {
                return Ok(false);
            }
            continue;
        }
        let mut near = (minimum - local_start[axis]) / local_direction[axis];
        let mut far = (maximum - local_start[axis]) / local_direction[axis];
        let mut sign = -1.;
        if near > far {
            std::mem::swap(&mut near, &mut far);
            sign = 1.;
        }
        if near > t_near {
            t_near = near;
            hit_axis = axis;
            hit_sign = sign;
        }
        if far < t_far {
            t_far = far;
        }
        if t_near > t_far {
            return Ok(false);
        }
    }
    if t_far < 0. || t_near < 0. || t_near > ray.length {
        return Ok(false);
    }
    let distance = t_near;
    if in_out_hit.is_hit() && distance >= in_out_hit.hit_distance {
        return Ok(true);
    }
    let mut local_normal = [0.; 3];
    local_normal[hit_axis] = hit_sign;
    let world_normal = implicit_transform.rotation.rotate(local_normal);
    in_out_hit.hit_particle = Some(0);
    in_out_hit.hit_position =
        std::array::from_fn(|axis| ray.start_pos[axis] + direction[axis] * distance);
    in_out_hit.hit_normal = world_normal;
    in_out_hit.hit_face_normal = world_normal;
    in_out_hit.hit_distance = distance;
    in_out_hit.hit_toi = distance / ray.length;
    in_out_hit.hit_face_index = -1;
    Ok(true)
}
