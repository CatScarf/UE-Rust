use ue_core::transform::FVector;

/// Per-particle rule adding stored external forces and torques.
#[derive(Clone, Copy, Debug, Default)]
pub struct FPerParticleExternalForces;

impl FPerParticleExternalForces {
    /// Construct an external forces rule.
    pub fn new() -> Self {
        Self
    }

    /// Add external force and torque to the particle accumulators.
    pub fn apply(
        &self,
        force: &mut FVector,
        external_force: FVector,
        torque: &mut FVector,
        external_torque: FVector,
    ) {
        for axis in 0..3 {
            force[axis] += external_force[axis];
            torque[axis] += external_torque[axis];
        }
    }
}
