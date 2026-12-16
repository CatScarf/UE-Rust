use crate::niagara_stateless_common::ENiagaraCoordinateSpace;

/// Stateless acceleration force module matching UE `UNiagaraStatelessModule_AccelerationForce`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleAccelerationForce {
    pub enabled: bool,
    pub coordinate_space: ENiagaraCoordinateSpace,
    pub acceleration_min: [f32; 3],
    pub acceleration_max: [f32; 3],
}

impl Default for UNiagaraStatelessModuleAccelerationForce {
    /// Construct a default zero acceleration force module in simulation space.
    fn default() -> Self {
        Self {
            enabled: true,
            coordinate_space: ENiagaraCoordinateSpace::Simulation,
            acceleration_min: [0.0; 3],
            acceleration_max: [0.0; 3],
        }
    }
}

impl UNiagaraStatelessModuleAccelerationForce {
    /// Accumulate acceleration range into `out_min` / `out_max` matching `BuildEmitterData`.
    pub fn build_emitter_data(
        &self,
        out_space: &mut ENiagaraCoordinateSpace,
        out_accel_min: &mut [f32; 3],
        out_accel_max: &mut [f32; 3],
    ) {
        if !self.enabled {
            return;
        }
        *out_space = self.coordinate_space;
        for a in 0..3 {
            out_accel_min[a] += self.acceleration_min[a];
            out_accel_max[a] += self.acceleration_max[a];
        }
    }
}
