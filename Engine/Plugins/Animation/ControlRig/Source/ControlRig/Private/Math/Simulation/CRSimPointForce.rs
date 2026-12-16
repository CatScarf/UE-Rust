use rig_vm::rig_vm_math_library as math_lib;
use rig_vm::rig_vm_math_library::FRigVMSimPoint;

/// Force field kind matching UE 6 ECRSimPointForceType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ECRSimPointForceType {
    #[default]
    Direction,
}

/// External point force field matching UE 6 FCRSimPointForce.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FCRSimPointForce {
    pub force_type: ECRSimPointForceType,
    pub vector: [f64; 3],
    pub coefficient: f32,
    pub normalize: bool,
}

impl Default for FCRSimPointForce {
    /// Construct a unit-coefficient directional force matching UE 6.
    fn default() -> Self {
        Self {
            force_type: ECRSimPointForceType::Direction,
            vector: [0.0; 3],
            coefficient: 1.0,
            normalize: false,
        }
    }
}

impl FCRSimPointForce {
    /// Evaluate external force vector acting on Point.
    pub fn calculate(&self, point: &FRigVMSimPoint, _delta_time: f32) -> [f64; 3] {
        if f64::from(point.mass) <= 1.0e-8 {
            return [0.0; 3];
        }
        match self.force_type {
            ECRSimPointForceType::Direction => {
                let base = if self.normalize {
                    math_lib::vec3_safe_normal(self.vector)
                } else {
                    self.vector
                };
                math_lib::vec3_scale(base, f64::from(self.coefficient))
            }
        }
    }
}
