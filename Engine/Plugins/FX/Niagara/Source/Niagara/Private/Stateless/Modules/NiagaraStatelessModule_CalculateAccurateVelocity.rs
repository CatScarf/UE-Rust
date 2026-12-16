use crate::compiled_data::FNiagaraVariableBase;

/// Stateless finite-difference velocity module matching UE `UNiagaraStatelessModule_CalculateAccurateVelocity`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleCalculateAccurateVelocity {
    pub enabled: bool,
}

impl Default for UNiagaraStatelessModuleCalculateAccurateVelocity {
    /// Construct an enabled accurate velocity calculation module.
    fn default() -> Self {
        Self { enabled: true }
    }
}

impl UNiagaraStatelessModuleCalculateAccurateVelocity {
    /// Return canonical velocity output variables matching `GetOutputVariables`.
    pub fn get_output_variables() -> Vec<FNiagaraVariableBase> {
        vec![
            FNiagaraVariableBase {
                name: "Velocity".to_string(),
                type_name: "Vec3".to_string(),
                ..Default::default()
            },
            FNiagaraVariableBase {
                name: "Previous.Velocity".to_string(),
                type_name: "Vec3".to_string(),
                ..Default::default()
            },
        ]
    }

    /// Compute `(Position - PreviousPosition) * InvDeltaTime` into current and previous velocity (`ParticleSimulate`).
    pub fn simulate_particles(
        &self,
        positions: &[[f32; 3]],
        previous_positions: &[[f32; 3]],
        inv_delta_time: f32,
        velocities: &mut [[f32; 3]],
        previous_velocities: &mut [[f32; 3]],
    ) {
        if !self.enabled {
            return;
        }
        let count = positions
            .len()
            .min(previous_positions.len())
            .min(velocities.len())
            .min(previous_velocities.len());
        for i in 0..count {
            let vel = [
                (positions[i][0] - previous_positions[i][0]) * inv_delta_time,
                (positions[i][1] - previous_positions[i][1]) * inv_delta_time,
                (positions[i][2] - previous_positions[i][2]) * inv_delta_time,
            ];
            velocities[i] = vel;
            previous_velocities[i] = vel;
        }
    }
}
