use ue_core::transform::FVector;

/// PBD distance spring constraints matching the upstream class name.
#[derive(Clone, Debug)]
pub struct FPBDSpringConstraints {
    constraints: Vec<[usize; 2]>,
    rest_lengths: Vec<f64>,
    particle_offset: usize,
    particle_count: usize,
    stiffness: f64,
}

impl FPBDSpringConstraints {
    /// Construct distance springs from local particle pairs and rest lengths.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        constraints: Vec<[usize; 2]>,
        rest_lengths: Vec<f64>,
    ) -> Result<Self, String> {
        if constraints.len() != rest_lengths.len() {
            return Err("Spring constraints and rest lengths differ in length".into());
        }
        for constraint in &constraints {
            if constraint.iter().any(|&index| index >= particle_count) {
                return Err("Spring constraint references a particle outside range".into());
            }
        }
        if rest_lengths
            .iter()
            .any(|value| !value.is_finite() || *value < 0.)
        {
            return Err("Spring rest lengths must be finite and non-negative".into());
        }
        Ok(Self {
            constraints,
            rest_lengths,
            particle_offset,
            particle_count,
            stiffness: 1.,
        })
    }

    /// Replace the spring stiffness fraction clamped into the valid range.
    pub fn set_stiffness(&mut self, stiffness: f64) -> Result<(), String> {
        if !stiffness.is_finite() || stiffness < 0. {
            return Err(format!("Invalid spring stiffness {stiffness}"));
        }
        self.stiffness = stiffness.clamp(0., 1.);
        Ok(())
    }

    /// Return the current spring stiffness fraction.
    pub fn get_stiffness(&self) -> f64 {
        self.stiffness
    }

    /// Borrow the pair constraints.
    pub fn get_constraints(&self) -> &[[usize; 2]] {
        &self.constraints
    }

    /// Borrow the rest lengths.
    pub fn get_rest_lengths(&self) -> &[f64] {
        &self.rest_lengths
    }

    /// Recompute rest lengths from the supplied reference positions.
    pub fn reset_rest_lengths(&mut self, positions: &[FVector]) -> Result<(), String> {
        if positions.len() < self.particle_offset + self.particle_count {
            return Err("Spring reference positions are too small".into());
        }
        for (index, constraint) in self.constraints.iter().enumerate() {
            let start = positions[constraint[0] + self.particle_offset];
            let end = positions[constraint[1] + self.particle_offset];
            self.rest_lengths[index] = (end[0] - start[0])
                .hypot(end[1] - start[1])
                .hypot(end[2] - start[2]);
        }
        Ok(())
    }

    /// Apply PBD distance spring projections to the cloth positions.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid spring time step {dt}"));
        }
        if positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("Spring particle arrays are too small".into());
        }
        for _ in 0..iterations {
            for (index, constraint) in self.constraints.iter().enumerate() {
                let start = constraint[0] + self.particle_offset;
                let end = constraint[1] + self.particle_offset;
                let delta: FVector =
                    std::array::from_fn(|axis| positions[end][axis] - positions[start][axis]);
                let length = delta[0].hypot(delta[1]).hypot(delta[2]);
                if length <= 1e-12 {
                    continue;
                }
                let direction = delta.map(|value| value / length);
                let weight_start = inverse_masses[start].max(0.);
                let weight_end = inverse_masses[end].max(0.);
                let denominator = weight_start + weight_end;
                if denominator <= 1e-12 {
                    continue;
                }
                let error = length - self.rest_lengths[index];
                let scale = error * self.stiffness / denominator;
                for axis in 0..3 {
                    positions[start][axis] += direction[axis] * scale * weight_start;
                    positions[end][axis] -= direction[axis] * scale * weight_end;
                }
            }
        }
        Ok(())
    }
}
