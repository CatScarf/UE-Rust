use ue_core::transform::FVector;

use crate::pbd_bending_constraints::calc_angle;

/// XPBD bending constraints with accumulated lambdas and buckling stiffness.
#[derive(Clone, Debug)]
pub struct FXPBDBendingConstraints {
    constraints: Vec<[usize; 4]>,
    rest_angles: Vec<f64>,
    lambdas: Vec<f64>,
    lambdas_damping: Vec<f64>,
    particle_offset: usize,
    particle_count: usize,
    stiffness: f64,
    buckling_ratio: f64,
    buckling_stiffness: f64,
    damping_ratio: f64,
}

impl FXPBDBendingConstraints {
    /// Construct bending constraints from local four-particle quads and rest angles.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        constraints: Vec<[usize; 4]>,
        rest_angles: Vec<f64>,
    ) -> Result<Self, String> {
        if constraints.len() != rest_angles.len() {
            return Err("XPBD bending constraints and rest angles differ".into());
        }
        for constraint in &constraints {
            if constraint.iter().any(|&index| index >= particle_count) {
                return Err("XPBD bending constraint references a particle outside range".into());
            }
        }
        if rest_angles.iter().any(|angle| !angle.is_finite()) {
            return Err("XPBD bending rest angles must be finite".into());
        }
        let count = constraints.len();
        Ok(Self {
            constraints,
            rest_angles,
            lambdas: vec![0.; count],
            lambdas_damping: vec![0.; count],
            particle_offset,
            particle_count,
            stiffness: 1e4,
            buckling_ratio: 0.,
            buckling_stiffness: 1e4,
            damping_ratio: 0.,
        })
    }

    /// Replace stiffness, buckling and damping properties.
    pub fn set_properties(
        &mut self,
        stiffness: f64,
        buckling_ratio: f64,
        buckling_stiffness: f64,
        damping_ratio: f64,
    ) -> Result<(), String> {
        let values = [stiffness, buckling_ratio, buckling_stiffness, damping_ratio];
        if values.iter().any(|value| !value.is_finite()) {
            return Err("XPBD bending properties must be finite".into());
        }
        if stiffness <= 0. || buckling_stiffness <= 0. {
            return Err("XPBD bending stiffness values must be positive".into());
        }
        self.stiffness = stiffness.clamp(1e-4, 1e7);
        self.buckling_ratio = buckling_ratio.clamp(0., 10.);
        self.buckling_stiffness = buckling_stiffness.clamp(1e-4, 1e7);
        self.damping_ratio = damping_ratio.clamp(0., 1000.);
        Ok(())
    }

    /// Return the configured XPBD bending stiffness.
    pub fn get_stiffness(&self) -> f64 {
        self.stiffness
    }

    /// Return the configured buckling ratio.
    pub fn get_buckling_ratio(&self) -> f64 {
        self.buckling_ratio
    }

    /// Return the configured damping ratio.
    pub fn get_damping_ratio(&self) -> f64 {
        self.damping_ratio
    }

    /// Borrow the constraints.
    pub fn get_constraints(&self) -> &[[usize; 4]] {
        &self.constraints
    }

    /// Borrow the rest angles.
    pub fn get_rest_angles(&self) -> &[f64] {
        &self.rest_angles
    }

    /// Borrow the accumulated constraint lambdas.
    pub fn get_lambdas(&self) -> &[f64] {
        &self.lambdas
    }

    /// Borrow the accumulated damping lambdas.
    pub fn get_lambdas_damping(&self) -> &[f64] {
        &self.lambdas_damping
    }

    /// Reset rest angles from the supplied particle positions.
    pub fn reset_rest_lengths(&mut self, positions: &[FVector]) -> Result<(), String> {
        if positions.len() < self.particle_offset + self.particle_count {
            return Err("XPBD bending positions are too small".into());
        }
        for (index, constraint) in self.constraints.iter().enumerate() {
            let points: [FVector; 4] =
                std::array::from_fn(|slot| positions[constraint[slot] + self.particle_offset]);
            self.rest_angles[index] = calc_angle(points[0], points[1], points[2], points[3]);
        }
        Ok(())
    }

    /// Apply XPBD bending projections with finite-difference angle gradients.
    pub fn apply(
        &mut self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid XPBD bending time step {dt}"));
        }
        if positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("XPBD bending particle arrays are too small".into());
        }
        self.lambdas.fill(0.);
        self.lambdas_damping.fill(0.);
        for _ in 0..iterations {
            for (constraint_index, constraint) in self.constraints.iter().enumerate() {
                let indices: [usize; 4] =
                    std::array::from_fn(|slot| constraint[slot] + self.particle_offset);
                let points = [
                    positions[indices[0]],
                    positions[indices[1]],
                    positions[indices[2]],
                    positions[indices[3]],
                ];
                let angle = calc_angle(points[0], points[1], points[2], points[3]);
                let rest_angle = self.rest_angles[constraint_index];
                let buckled = self.buckling_ratio > 0.
                    && std::f64::consts::PI - angle.abs()
                        < self.buckling_ratio * (std::f64::consts::PI - rest_angle.abs());
                let stiffness = if buckled {
                    self.buckling_stiffness
                } else {
                    self.stiffness
                };
                let alpha_tilde = (1. / stiffness) / (dt * dt);
                let mut gradients = [[0.; 3]; 4];
                let epsilon = 1e-6;
                for slot in 0..4 {
                    for axis in 0..3 {
                        let mut plus = points;
                        let mut minus = points;
                        plus[slot][axis] += epsilon;
                        minus[slot][axis] -= epsilon;
                        let plus_angle = calc_angle(plus[0], plus[1], plus[2], plus[3]);
                        let minus_angle = calc_angle(minus[0], minus[1], minus[2], minus[3]);
                        gradients[slot][axis] = (plus_angle - minus_angle) / (2. * epsilon);
                    }
                }
                let gradient_norm: f64 = (0..4)
                    .map(|slot| {
                        inverse_masses[indices[slot]].max(0.)
                            * (gradients[slot][0] * gradients[slot][0]
                                + gradients[slot][1] * gradients[slot][1]
                                + gradients[slot][2] * gradients[slot][2])
                    })
                    .sum();
                let denominator = gradient_norm + alpha_tilde;
                if denominator <= 1e-18 {
                    continue;
                }
                let constraint_error = angle - rest_angle;
                let lambda = self.lambdas[constraint_index];
                let delta_lambda = (-constraint_error - alpha_tilde * lambda) / denominator;
                self.lambdas[constraint_index] = lambda + delta_lambda;
                for slot in 0..4 {
                    let weight = inverse_masses[indices[slot]].max(0.) * delta_lambda;
                    for axis in 0..3 {
                        positions[indices[slot]][axis] += gradients[slot][axis] * weight;
                    }
                }
            }
        }
        Ok(())
    }
}
