use crate::cr_sim_utils::FCRSimUtils;
use rig_vm::rig_vm_math_library as math_lib;
use rig_vm::rig_vm_math_library::FRigVMSimPoint;

/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f64 = 1.0e-8;

/// Constraint projection mode matching UE 6 ECRSimConstraintType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ECRSimConstraintType {
    #[default]
    Distance,
    DistanceFromA,
    DistanceFromB,
    Plane,
}

/// Positional point constraint matching UE 6 FCRSimPointConstraint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FCRSimPointConstraint {
    pub constraint_type: ECRSimConstraintType,
    pub subject_a: i32,
    pub subject_b: i32,
    pub data_a: [f64; 3],
    pub data_b: [f64; 3],
}

impl Default for FCRSimPointConstraint {
    /// Construct a distance constraint with INDEX_NONE subjects.
    fn default() -> Self {
        Self {
            constraint_type: ECRSimConstraintType::Distance,
            subject_a: -1,
            subject_b: -1,
            data_a: [0.0; 3],
            data_b: [0.0; 3],
        }
    }
}

impl FCRSimPointConstraint {
    /// Project PointA and PointB to satisfy this distance or plane constraint.
    pub fn apply(&self, point_a: &mut FRigVMSimPoint, point_b: &mut FRigVMSimPoint) {
        match self.constraint_type {
            ECRSimConstraintType::Distance
            | ECRSimConstraintType::DistanceFromA
            | ECRSimConstraintType::DistanceFromB => {
                let (weight_a, weight_b) = match self.constraint_type {
                    ECRSimConstraintType::Distance => {
                        FCRSimUtils::compute_weights_from_mass(point_a.mass, point_b.mass)
                    }
                    ECRSimConstraintType::DistanceFromA => (0.0, 1.0),
                    ECRSimConstraintType::DistanceFromB | ECRSimConstraintType::Plane => (1.0, 0.0),
                };
                if f64::from(weight_a + weight_b) <= SMALL_NUMBER {
                    return;
                }
                let equilibrium = self.data_a[0];
                let direction = math_lib::vec3_sub(point_a.position, point_b.position);
                let distance = math_lib::vec3_len(direction);
                if distance < SMALL_NUMBER {
                    return;
                }
                let displacement =
                    math_lib::vec3_scale(direction, (equilibrium - distance) / distance);
                point_a.position = math_lib::vec3_add(
                    point_a.position,
                    math_lib::vec3_scale(displacement, f64::from(weight_a)),
                );
                point_b.position = math_lib::vec3_sub(
                    point_b.position,
                    math_lib::vec3_scale(displacement, f64::from(weight_b)),
                );
            }
            ECRSimConstraintType::Plane => {
                let plane_point = self.data_a;
                let plane_normal = self.data_b;
                let direction = math_lib::vec3_sub(point_a.position, plane_point);
                let dist = math_lib::vec3_dot(plane_normal, direction);
                point_a.position =
                    math_lib::vec3_sub(point_a.position, math_lib::vec3_scale(plane_normal, dist));
            }
        }
    }
}
