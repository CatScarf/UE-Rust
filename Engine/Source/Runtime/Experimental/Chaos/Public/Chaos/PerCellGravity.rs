use ue_core::transform::FVector;

/// Grid-cell gravity rule with a constant acceleration per cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TPerCellGravity {
    pub acceleration: FVector,
}

impl Default for TPerCellGravity {
    /// Construct gravity with the upstream default direction and magnitude.
    fn default() -> Self {
        Self {
            acceleration: [0., -9.8, 0.],
        }
    }
}

impl TPerCellGravity {
    /// Construct cell gravity from a direction and magnitude.
    pub fn new(direction: FVector, magnitude: f64) -> Result<Self, String> {
        if !direction.iter().all(|value| value.is_finite()) || !magnitude.is_finite() {
            return Err("Invalid per-cell gravity input".into());
        }
        Ok(Self {
            acceleration: direction.map(|value| value * magnitude),
        })
    }

    /// Add gravity to one grid face velocity component.
    pub fn apply(&self, axis: usize, velocity_component: &mut f64, dt: f64) -> Result<(), String> {
        if axis >= 3 || !dt.is_finite() || dt < 0. {
            return Err("Invalid per-cell gravity apply input".into());
        }
        *velocity_component += self.acceleration[axis] * dt;
        Ok(())
    }
}

/// Double precision per-cell gravity alias.
pub type FPerCellGravity = TPerCellGravity;
