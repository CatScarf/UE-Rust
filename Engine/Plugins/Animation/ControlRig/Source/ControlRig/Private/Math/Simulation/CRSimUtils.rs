/// Small epsilon matching UE 6 SMALL_NUMBER (1e-8).
const SMALL_NUMBER: f32 = 1.0e-8;

/// Simulation helper utilities matching UE 6 FCRSimUtils.
pub struct FCRSimUtils;

impl FCRSimUtils {
    /// Compute inverse-mass distribution weights (WeightA, WeightB) matching UE 6 ComputeWeightsFromMass.
    pub fn compute_weights_from_mass(mass_a: f32, mass_b: f32) -> (f32, f32) {
        let dyn_a = mass_a > SMALL_NUMBER;
        let dyn_b = mass_b > SMALL_NUMBER;
        if dyn_a && !dyn_b {
            return (1.0, 0.0);
        }
        if !dyn_a && dyn_b {
            return (0.0, 1.0);
        }
        let combined = mass_a + mass_b;
        if combined > SMALL_NUMBER {
            (
                (mass_b / combined).clamp(0.0, 1.0),
                (mass_a / combined).clamp(0.0, 1.0),
            )
        } else {
            (0.0, 0.0)
        }
    }
}
