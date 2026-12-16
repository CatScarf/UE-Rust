use crate::rig_vm_math_library as math_lib;
use crate::rig_vm_math_library::FRigVMSimPoint;

/// Small epsilon matching UE_SMALL_NUMBER (1e-8).
const UE_SMALL_NUMBER: f32 = 1.0e-8;

/// Verlet spring position integrator matching UE 6 FRigVMFunction_VerletIntegrateVector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionVerletIntegrateVector {
    pub target: [f64; 3],
    pub strength: f32,
    pub damp: f32,
    pub blend: f32,
    pub force: [f64; 3],
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub acceleration: [f64; 3],
    pub point: FRigVMSimPoint,
    pub initialized: bool,
}

impl Default for FRigVMFunctionVerletIntegrateVector {
    /// Construct with UE 6 defaults (Strength=64, Damp=0.01, Blend=5).
    fn default() -> Self {
        Self {
            target: [0.0; 3],
            strength: 64.0,
            damp: 0.01,
            blend: 5.0,
            force: [0.0; 3],
            position: [0.0; 3],
            velocity: [0.0; 3],
            acceleration: [0.0; 3],
            point: FRigVMSimPoint::default(),
            initialized: false,
        }
    }
}

impl FRigVMFunctionVerletIntegrateVector {
    /// Step Verlet spring integration toward Target matching UE 6 VerletIntegrateVector_Execute.
    pub fn execute(&mut self, delta_time: f32) {
        if !self.initialized {
            self.point.mass = 1.0;
            self.point.position = self.target;
            self.position = self.target;
            self.point.linear_velocity = [0.0; 3];
            self.velocity = [0.0; 3];
            self.acceleration = [0.0; 3];
            self.initialized = true;
        }
        self.point.linear_damping = self.damp;
        if delta_time > UE_SMALL_NUMBER {
            let dt = f64::from(delta_time);
            let spring_force = math_lib::vec3_scale(
                math_lib::vec3_sub(self.target, self.point.position),
                f64::from(self.strength.max(0.0001)),
            );
            let external = math_lib::vec3_scale(self.force, dt * 60.0);
            let combined_force = math_lib::vec3_add(spring_force, external);
            let previous_velocity = self.point.linear_velocity;
            self.point = self
                .point
                .integrate_verlet(combined_force, self.blend, delta_time);
            self.acceleration = math_lib::vec3_scale(
                math_lib::vec3_sub(self.point.linear_velocity, previous_velocity),
                1.0 / dt,
            );
            self.position = self.point.position;
            self.velocity = self.point.linear_velocity;
        }
    }
}
