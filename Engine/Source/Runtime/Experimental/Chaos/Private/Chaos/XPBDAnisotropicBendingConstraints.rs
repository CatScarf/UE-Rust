use ue_core::transform::FVector;

use crate::pbd_bending_constraints::calc_angle;

/// Anisotropic XPBD bending constraints using finite-difference dihedral gradients.
#[derive(Clone, Debug)]
pub struct FXPBDAnisotropicBendingConstraints {
    constraints: Vec<[usize; 4]>,
    rest_angles: Vec<f64>,
    base_multipliers: Vec<FVector>,
    particle_offset: usize,
    particle_count: usize,
    stiffness_warp: f64,
    stiffness_weft: f64,
    stiffness_bias: f64,
    buckling_ratio: f64,
    damping_ratio: f64,
}

impl FXPBDAnisotropicBendingConstraints {
    /// Construct anisotropic bending constraints from local four-particle quads.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        constraints: Vec<[usize; 4]>,
        rest_angles: Vec<f64>,
    ) -> Result<Self, String> {
        if constraints.len() != rest_angles.len() {
            return Err("Anisotropic bending constraints and rest angles differ in length".into());
        }
        if constraints
            .iter()
            .any(|constraint| constraint.iter().any(|&index| index >= particle_count))
        {
            return Err(
                "Anisotropic bending constraint references a particle outside range".into(),
            );
        }
        if rest_angles.iter().any(|angle| !angle.is_finite()) {
            return Err("Anisotropic bending rest angles must be finite".into());
        }
        let count = constraints.len();
        Ok(Self {
            constraints,
            rest_angles,
            base_multipliers: vec![[1., 1., 1.]; count],
            particle_offset,
            particle_count,
            stiffness_warp: 1.,
            stiffness_weft: 1.,
            stiffness_bias: 1.,
            buckling_ratio: 0.,
            damping_ratio: 0.,
        })
    }

    /// Replace warp, weft and bias stiffness plus buckling and damping properties.
    pub fn set_properties(
        &mut self,
        stiffness_warp: f64,
        stiffness_weft: f64,
        stiffness_bias: f64,
        buckling_ratio: f64,
        damping_ratio: f64,
    ) -> Result<(), String> {
        let values = [
            stiffness_warp,
            stiffness_weft,
            stiffness_bias,
            buckling_ratio,
            damping_ratio,
        ];
        if values.iter().any(|value| !value.is_finite()) {
            return Err("Anisotropic bending properties must be finite".into());
        }
        self.stiffness_warp = stiffness_warp.clamp(0., 1e7);
        self.stiffness_weft = stiffness_weft.clamp(0., 1e7);
        self.stiffness_bias = stiffness_bias.clamp(0., 1e7);
        self.buckling_ratio = buckling_ratio.clamp(0., 10.);
        self.damping_ratio = damping_ratio.clamp(0., 1000.);
        Ok(())
    }

    /// Borrow the anisotropic bending constraints.
    pub fn get_constraints(&self) -> &[[usize; 4]] {
        &self.constraints
    }

    /// Borrow the rest angles.
    pub fn get_rest_angles(&self) -> &[f64] {
        &self.rest_angles
    }

    /// Borrow the warp, weft and bias base multipliers.
    pub fn get_warp_weft_bias_base_multipliers(&self) -> &[FVector] {
        &self.base_multipliers
    }

    /// Replace per-constraint warp, weft and bias base multipliers.
    pub fn set_warp_weft_bias_base_multipliers(
        &mut self,
        multipliers: Vec<FVector>,
    ) -> Result<(), String> {
        if multipliers.len() != self.constraints.len() {
            return Err("Anisotropic bending multipliers and constraints differ in length".into());
        }
        if multipliers
            .iter()
            .any(|value| value.iter().any(|component| !component.is_finite()))
        {
            return Err("Anisotropic bending multipliers must be finite".into());
        }
        self.base_multipliers = multipliers;
        Ok(())
    }

    /// Return the configured damping ratio.
    pub fn get_damping_ratio(&self) -> f64 {
        self.damping_ratio
    }

    /// Return the configured buckling ratio.
    pub fn get_buckling_ratio(&self) -> f64 {
        self.buckling_ratio
    }

    /// Reset rest angles from the supplied reference positions.
    pub fn reset_rest_lengths(&mut self, positions: &[FVector]) -> Result<(), String> {
        if positions.len() < self.particle_offset + self.particle_count {
            return Err("Anisotropic bending positions are too short".into());
        }
        for (index, constraint) in self.constraints.iter().enumerate() {
            let p0 = positions[constraint[0] + self.particle_offset];
            let p1 = positions[constraint[1] + self.particle_offset];
            let p2 = positions[constraint[2] + self.particle_offset];
            let p3 = positions[constraint[3] + self.particle_offset];
            self.rest_angles[index] = calc_angle(p0, p1, p2, p3);
        }
        Ok(())
    }

    /// Apply anisotropic bending projections to cloth positions.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid anisotropic bending time step {dt}"));
        }
        if positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("Anisotropic bending particle arrays are too small".into());
        }
        if iterations == 0 {
            return Ok(());
        }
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
                let multipliers = self.base_multipliers[constraint_index];
                let weight_sum = multipliers.iter().sum::<f64>();
                let stiffness = if weight_sum > 1e-12 {
                    (self.stiffness_warp * multipliers[0]
                        + self.stiffness_weft * multipliers[1]
                        + self.stiffness_bias * multipliers[2])
                        / weight_sum
                } else {
                    0.
                };
                let buckled = self.buckling_ratio > 0.
                    && std::f64::consts::PI - angle.abs()
                        < self.buckling_ratio * (std::f64::consts::PI - rest_angle.abs());
                let stiffness = if buckled {
                    stiffness * (1. - self.buckling_ratio.clamp(0., 1.))
                } else {
                    stiffness
                };
                let stiffness = stiffness.clamp(0., 1.);
                if stiffness <= 0. {
                    continue;
                }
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
                let denominator: f64 = (0..4)
                    .map(|slot| {
                        inverse_masses[indices[slot]].max(0.)
                            * (gradients[slot][0] * gradients[slot][0]
                                + gradients[slot][1] * gradients[slot][1]
                                + gradients[slot][2] * gradients[slot][2])
                    })
                    .sum();
                if denominator <= 1e-18 {
                    continue;
                }
                let limit = std::f64::consts::PI * 0.25;
                let delta = (stiffness * (angle - rest_angle)).clamp(-limit, limit);
                let scale = delta / denominator;
                for slot in 0..4 {
                    let weight = inverse_masses[indices[slot]].max(0.) * scale;
                    for axis in 0..3 {
                        positions[indices[slot]][axis] -= gradients[slot][axis] * weight;
                    }
                }
            }
        }
        Ok(())
    }
}
