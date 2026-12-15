use ue_core::transform::FVector;

/// XPBD distance spring constraints with compliance and accumulated lambda.
#[derive(Clone, Debug)]
pub struct FXPBDSpringConstraints {
    constraints: Vec<[usize; 2]>,
    rest_lengths: Vec<f64>,
    lambdas: Vec<f64>,
    particle_offset: usize,
    particle_count: usize,
    stiffness: f64,
    damping: f64,
}

impl FXPBDSpringConstraints {
    /// Construct XPBD springs from local particle pairs and rest lengths.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        constraints: Vec<[usize; 2]>,
        rest_lengths: Vec<f64>,
    ) -> Result<Self, String> {
        if constraints.len() != rest_lengths.len() {
            return Err("XPBD spring constraints and rest lengths differ".into());
        }
        for constraint in &constraints {
            if constraint.iter().any(|&index| index >= particle_count) {
                return Err("XPBD spring references a particle outside range".into());
            }
        }
        if rest_lengths
            .iter()
            .any(|value| !value.is_finite() || *value < 0.)
        {
            return Err("XPBD spring rest lengths must be finite and non-negative".into());
        }
        let count = constraints.len();
        Ok(Self {
            constraints,
            rest_lengths,
            lambdas: vec![0.; count],
            particle_offset,
            particle_count,
            stiffness: 1e4,
            damping: 0.,
        })
    }

    /// Replace the XPBD spring stiffness and damping values.
    pub fn set_properties(&mut self, stiffness: f64, damping: f64) -> Result<(), String> {
        if !stiffness.is_finite() || !damping.is_finite() || stiffness <= 0. || damping < 0. {
            return Err("XPBD spring properties must be finite with positive stiffness".into());
        }
        self.stiffness = stiffness.clamp(1e-4, 1e7);
        self.damping = damping.clamp(0., 1000.);
        Ok(())
    }

    /// Return the configured XPBD stiffness.
    pub fn get_stiffness(&self) -> f64 {
        self.stiffness
    }

    /// Return the configured damping ratio.
    pub fn get_damping(&self) -> f64 {
        self.damping
    }

    /// Borrow the pair constraints.
    pub fn get_constraints(&self) -> &[[usize; 2]] {
        &self.constraints
    }

    /// Borrow the accumulated constraint lambdas.
    pub fn get_lambdas(&self) -> &[f64] {
        &self.lambdas
    }

    /// Apply XPBD distance spring projections to the cloth positions.
    pub fn apply(
        &mut self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid XPBD spring time step {dt}"));
        }
        if positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("XPBD spring particle arrays are too small".into());
        }
        self.lambdas.fill(0.);
        let compliance = 1. / self.stiffness;
        let alpha_tilde = compliance / (dt * dt);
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
                let denominator = weight_start + weight_end + alpha_tilde;
                if denominator <= 1e-18 {
                    continue;
                }
                let constraint_error = length - self.rest_lengths[index];
                let lambda = self.lambdas[index];
                let delta_lambda = (-constraint_error - alpha_tilde * lambda) / denominator;
                self.lambdas[index] = lambda + delta_lambda;
                for axis in 0..3 {
                    positions[start][axis] -= direction[axis] * delta_lambda * weight_start;
                    positions[end][axis] += direction[axis] * delta_lambda * weight_end;
                }
            }
        }
        Ok(())
    }
}
