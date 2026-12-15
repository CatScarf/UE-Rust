use ue_core::transform::FVector;

/// Per-particle PBD Euler position step rule.
#[derive(Clone, Copy, Debug, Default)]
pub struct FPerParticlePBDEulerStep;

impl FPerParticlePBDEulerStep {
    /// Construct an empty PBD Euler step rule.
    pub fn new() -> Self {
        Self
    }

    /// Integrate a predicted position from the current position and velocity.
    pub fn apply_helper(
        &self,
        position: FVector,
        velocity: FVector,
        dt: f64,
    ) -> Result<FVector, String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid PBD Euler step dt {dt}"));
        }
        Ok(std::array::from_fn(|axis| {
            position[axis] + velocity[axis] * dt
        }))
    }
}
