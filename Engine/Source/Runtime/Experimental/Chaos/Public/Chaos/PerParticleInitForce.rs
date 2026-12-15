use ue_core::transform::FVector;

/// Per-particle rule that clears accumulated accelerations.
#[derive(Clone, Copy, Debug, Default)]
pub struct FPerParticleInitForce;

impl FPerParticleInitForce {
    /// Construct an empty force initialization rule.
    pub fn new() -> Self {
        Self
    }

    /// Clear linear and angular acceleration for one particle.
    pub fn apply(&self, acceleration: &mut FVector, angular_acceleration: &mut FVector) {
        *acceleration = [0.; 3];
        *angular_acceleration = [0.; 3];
    }
}
