use crate::cr_sim_utils::FCRSimUtils;
use rig_vm::rig_vm_math_library as math_lib;
use rig_vm::rig_vm_math_library::FRigVMSimPoint;

/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f64 = 1.0e-8;

/// Two-point Hookean linear spring matching UE 6 FCRSimLinearSpring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FCRSimLinearSpring {
    pub subject_a: i32,
    pub subject_b: i32,
    pub coefficient: f32,
    pub equilibrium: f32,
}

impl Default for FCRSimLinearSpring {
    /// Construct with UE 6 defaults (INDEX_NONE, Coefficient=32, Equilibrium=-1).
    fn default() -> Self {
        Self {
            subject_a: -1,
            subject_b: -1,
            coefficient: 32.0,
            equilibrium: -1.0,
        }
    }
}

impl FCRSimLinearSpring {
    /// Calculate mass-weighted restoring forces (ForceA, ForceB) on PointA and PointB.
    pub fn calculate_for_points(
        &self,
        point_a: &FRigVMSimPoint,
        point_b: &FRigVMSimPoint,
    ) -> ([f64; 3], [f64; 3]) {
        let (weight_a, weight_b) =
            FCRSimUtils::compute_weights_from_mass(point_a.mass, point_b.mass);
        if f64::from(weight_a + weight_b) <= SMALL_NUMBER {
            return ([0.0; 3], [0.0; 3]);
        }
        let direction = math_lib::vec3_sub(point_a.position, point_b.position);
        let distance = math_lib::vec3_len(direction);
        if distance < SMALL_NUMBER {
            return ([0.0; 3], [0.0; 3]);
        }
        let displacement = math_lib::vec3_scale(
            direction,
            (f64::from(self.equilibrium) - distance) / distance,
        );
        let force_a = math_lib::vec3_scale(displacement, f64::from(self.coefficient * weight_a));
        let force_b = math_lib::vec3_scale(displacement, -f64::from(self.coefficient * weight_b));
        (force_a, force_b)
    }
}
