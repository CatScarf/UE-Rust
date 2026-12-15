use ue_core::transform::FVector;

/// Shape matching constraint pulling particles toward target positions.
#[derive(Clone, Debug)]
pub struct FPBDShapeConstraints {
    target_positions: Vec<FVector>,
    particle_offset: usize,
    particle_count: usize,
    stiffness: f64,
}

impl FPBDShapeConstraints {
    /// Construct shape constraints with global target positions.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        target_positions: Vec<FVector>,
        stiffness: f64,
    ) -> Result<Self, String> {
        if target_positions.len() < particle_offset + particle_count {
            return Err("Shape constraint target positions are too short".into());
        }
        if target_positions
            .iter()
            .any(|position| position.iter().any(|value| !value.is_finite()))
            || !stiffness.is_finite()
        {
            return Err("Shape constraint inputs must be finite".into());
        }
        Ok(Self {
            target_positions,
            particle_offset,
            particle_count,
            stiffness: stiffness.clamp(0., 1.),
        })
    }

    /// Replace the shape stiffness fraction.
    pub fn set_properties(&mut self, stiffness: f64) -> Result<(), String> {
        if !stiffness.is_finite() {
            return Err("Shape constraint stiffness must be finite".into());
        }
        self.stiffness = stiffness.clamp(0., 1.);
        Ok(())
    }

    /// Return the shape stiffness fraction.
    pub fn get_stiffness(&self) -> f64 {
        self.stiffness
    }

    /// Borrow the target positions.
    pub fn get_target_positions(&self) -> &[FVector] {
        &self.target_positions
    }

    /// Apply shape projections to positions within the particle range.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid shape constraint time step {dt}"));
        }
        if positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("Shape constraint particle arrays are too small".into());
        }
        for _ in 0..iterations {
            for local_index in 0..self.particle_count {
                let index = self.particle_offset + local_index;
                if inverse_masses[index] <= 0. {
                    continue;
                }
                let target = self.target_positions[index];
                for axis in 0..3 {
                    positions[index][axis] -=
                        self.stiffness * (positions[index][axis] - target[axis]);
                }
            }
        }
        Ok(())
    }
}
