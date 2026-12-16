use ue_core::transform::FVector;

/// Ground plane constraint clamping the Y coordinate of a PBD particle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FPerParticlePBDGroundConstraint {
    pub height: f64,
}

impl FPerParticlePBDGroundConstraint {
    /// Construct a ground constraint at the given plane height.
    pub fn new(height: f64) -> Result<Self, String> {
        if !height.is_finite() {
            return Err("Invalid ground constraint height".into());
        }
        Ok(Self { height })
    }

    /// Clamp a dynamic particle position onto or above the ground plane.
    pub fn apply(&self, position: &mut FVector, inverse_mass: f64) -> Result<(), String> {
        if !inverse_mass.is_finite() || inverse_mass < 0. {
            return Err("Invalid ground constraint inverse mass".into());
        }
        if position[1] >= self.height || inverse_mass == 0. {
            return Ok(());
        }
        position[1] = self.height;
        Ok(())
    }
}
