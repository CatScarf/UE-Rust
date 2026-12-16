use crate::control_rig_math_library::FControlRigMathLibrary;
use rig_vm::rig_vm_math_library as math_lib;
use rig_vm::rig_vm_math_library::{ERigVMAnimEasingType, FRigVMSimPoint};
use ue_core::transform::FTransform;

/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f64 = 1.0e-8;

/// Soft collision primitive shape matching UE 6 ECRSimSoftCollisionType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ECRSimSoftCollisionType {
    Plane,
    #[default]
    Sphere,
    Cone,
}

/// Soft repulsive collision volume matching UE 6 FCRSimSoftCollision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FCRSimSoftCollision {
    pub transform: FTransform,
    pub shape_type: ECRSimSoftCollisionType,
    pub minimum_distance: f32,
    pub maximum_distance: f32,
    pub falloff_type: ERigVMAnimEasingType,
    pub coefficient: f32,
    pub inverted: bool,
}

impl Default for FCRSimSoftCollision {
    /// Construct UE 6 default sphere collider (Min=10, Max=20, CubicEaseIn, Coefficient=64).
    fn default() -> Self {
        Self {
            transform: FTransform::identity(),
            shape_type: ECRSimSoftCollisionType::Sphere,
            minimum_distance: 10.0,
            maximum_distance: 20.0,
            falloff_type: ERigVMAnimEasingType::CubicEaseIn,
            coefficient: 64.0,
            inverted: false,
        }
    }
}

impl FCRSimSoftCollision {
    /// Compute eased repulsion falloff weight and push direction matching CalculateFalloff.
    pub fn calculate_falloff(collision: &Self, position: [f64; 3], size: f32) -> (f32, [f64; 3]) {
        let xform = &collision.transform;
        let mut distance = 0.0f32;
        let mut out_dir;
        match collision.shape_type {
            ECRSimSoftCollisionType::Plane => {
                out_dir = math_lib::quat_rotate_vector(xform.rotation, [0.0, 0.0, 1.0]);
                let local_z = math_lib::transform_inverse_position(xform, position)[2] as f32;
                distance = (local_z - size).max(0.0);
            }
            ECRSimSoftCollisionType::Sphere => {
                out_dir = math_lib::vec3_sub(position, xform.translation);
                distance = (math_lib::vec3_len(out_dir) as f32 - size).max(0.0);
                if f64::from(distance) > SMALL_NUMBER {
                    out_dir = math_lib::vec3_safe_normal(out_dir);
                }
            }
            ECRSimSoftCollisionType::Cone => {
                let dir = math_lib::vec3_sub(position, xform.translation);
                let z_axis = math_lib::quat_rotate_vector(xform.rotation, [0.0, 0.0, 1.0]);
                let tip = math_lib::vec3_add(
                    xform.translation,
                    math_lib::vec3_scale(z_axis, math_lib::vec3_len(dir)),
                );
                out_dir = math_lib::vec3_sub(position, tip);
                let out_len = math_lib::vec3_len(out_dir);
                if out_len > 1.0e-4 {
                    out_dir = math_lib::vec3_scale(out_dir, 1.0 / out_len);
                    let shrunk_len = (out_len as f32 - size).max(0.0);
                    if shrunk_len > 1.0e-4 {
                        let shrunk_pos = math_lib::vec3_add(
                            tip,
                            math_lib::vec3_scale(out_dir, f64::from(shrunk_len)),
                        );
                        let ang = FControlRigMathLibrary::angle_between(
                            math_lib::vec3_sub(shrunk_pos, xform.translation),
                            z_axis,
                        );
                        distance = ang.to_degrees() * 2.0;
                    }
                }
            }
        }
        if collision.inverted {
            out_dir = [-out_dir[0], -out_dir[1], -out_dir[2]];
        }
        if collision.maximum_distance <= collision.minimum_distance {
            let weight = if distance < collision.minimum_distance {
                if collision.inverted { 0.0 } else { 1.0 }
            } else if collision.inverted {
                1.0
            } else {
                0.0
            };
            return (weight, out_dir);
        }
        let mut ratio = if distance < collision.minimum_distance {
            1.0
        } else if distance < collision.maximum_distance {
            let t = (distance - collision.minimum_distance)
                / (collision.maximum_distance - collision.minimum_distance);
            1.0 - t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if collision.inverted {
            ratio = 1.0 - ratio;
        }
        (
            FControlRigMathLibrary::ease_float(ratio, collision.falloff_type),
            out_dir,
        )
    }

    /// Evaluate soft collision repulsion force on Point.
    pub fn calculate_for_point(&self, point: &FRigVMSimPoint, _delta_time: f32) -> [f64; 3] {
        if f64::from(point.mass) <= SMALL_NUMBER {
            return [0.0; 3];
        }
        let (falloff, dir) = Self::calculate_falloff(self, point.position, point.size);
        math_lib::vec3_scale(dir, f64::from(falloff * self.coefficient))
    }
}
