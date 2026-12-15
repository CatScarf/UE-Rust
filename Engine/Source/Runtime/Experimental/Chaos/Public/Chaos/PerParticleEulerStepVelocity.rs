use ue_core::transform::FVector;

/// Per-particle Euler velocity integration rule.
#[derive(Clone, Copy, Debug, Default)]
pub struct FPerParticleEulerStepVelocity;

impl FPerParticleEulerStepVelocity {
    /// Construct an empty Euler velocity rule.
    pub fn new() -> Self {
        Self
    }

    /// Integrate linear and angular velocity for a dynamic particle.
    pub fn apply(
        &self,
        velocity: &mut FVector,
        angular_velocity: &mut FVector,
        acceleration: FVector,
        angular_acceleration: FVector,
        inverse_mass: f64,
        dt: f64,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. || inverse_mass < 0. || !inverse_mass.is_finite() {
            return Err("Invalid Euler velocity step input".into());
        }
        if inverse_mass == 0. {
            return Ok(());
        }
        for axis in 0..3 {
            velocity[axis] += acceleration[axis] * dt;
            angular_velocity[axis] += angular_acceleration[axis] * dt;
        }
        Ok(())
    }
}
