use ue_core::transform::FVector;

/// Minimum allowed long-range tether scale.
pub const MIN_TETHER_SCALE: f64 = 0.01;
/// Maximum allowed long-range tether scale.
pub const MAX_TETHER_SCALE: f64 = 10.;

/// One long-range tether matching the upstream start, end, reference length tuple.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FTether {
    pub start_index: usize,
    pub end_index: usize,
    pub ref_length: f64,
}

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Long-range tether constraints for cloth XPBD simulation.
#[derive(Clone, Debug)]
pub struct FPBDLongRangeConstraints {
    tethers: Vec<FTether>,
    particle_offset: usize,
    particle_count: usize,
    stiffness: f64,
    tether_scale: f64,
}

impl FPBDLongRangeConstraints {
    /// Construct tether constraints from explicit tethers and scalar properties.
    pub fn new(
        tethers: Vec<FTether>,
        particle_offset: usize,
        particle_count: usize,
        stiffness: f64,
        tether_scale: f64,
    ) -> Result<Self, String> {
        let mut constraints = Self {
            tethers,
            particle_offset,
            particle_count,
            stiffness: 1.,
            tether_scale: 1.,
        };
        constraints.set_properties(stiffness, tether_scale)?;
        constraints.validate()?;
        Ok(constraints)
    }

    /// Validate tether particle indices and reference lengths.
    fn validate(&self) -> Result<(), String> {
        for (index, tether) in self.tethers.iter().enumerate() {
            if tether.start_index >= self.particle_count || tether.end_index >= self.particle_count
            {
                return Err(format!(
                    "Long-range tether {index} references a particle outside {}-particle range",
                    self.particle_count
                ));
            }
            if !tether.ref_length.is_finite() || tether.ref_length < 0. {
                return Err(format!("Long-range tether {index} has invalid length"));
            }
        }
        Ok(())
    }

    /// Clamp tether scale and stiffness to the upstream valid ranges.
    pub fn set_properties(&mut self, stiffness: f64, tether_scale: f64) -> Result<(), String> {
        if !stiffness.is_finite() || !tether_scale.is_finite() {
            return Err("Long-range tether properties must be finite".into());
        }
        self.stiffness = stiffness.clamp(0., 1.);
        self.tether_scale = tether_scale.clamp(MIN_TETHER_SCALE, MAX_TETHER_SCALE);
        Ok(())
    }

    /// Borrow every stored tether.
    pub fn tethers(&self) -> &[FTether] {
        &self.tethers
    }

    /// Return the particle offset used by tether indices.
    pub fn particle_offset(&self) -> usize {
        self.particle_offset
    }

    /// Return the number of particles covered by the constraint.
    pub fn particle_count(&self) -> usize {
        self.particle_count
    }

    /// Return the current long-range stiffness.
    pub fn stiffness(&self) -> f64 {
        self.stiffness
    }

    /// Return the current tether scale.
    pub fn tether_scale(&self) -> f64 {
        self.tether_scale
    }

    /// Apply XPBD tether projections to the supplied cloth positions.
    pub fn apply_constraints(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        _dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if positions.len() < self.particle_count
            || inverse_masses.len() < self.particle_count
            || iterations == 0
        {
            return Err("Long-range tether arrays are too small or have no iterations".into());
        }
        for _ in 0..iterations {
            for tether in &self.tethers {
                let start = tether.start_index + self.particle_offset;
                let end = tether.end_index + self.particle_offset;
                let Some(&start_position) = positions.get(start) else {
                    return Err(format!("Long-range tether start {start} is out of range"));
                };
                let Some(&end_position) = positions.get(end) else {
                    return Err(format!("Long-range tether end {end} is out of range"));
                };
                let delta: FVector =
                    std::array::from_fn(|axis| end_position[axis] - start_position[axis]);
                let length = magnitude(delta);
                let target_length = tether.ref_length * self.tether_scale;
                if !length.is_finite() || length <= target_length || length <= 1e-12 {
                    continue;
                }
                let direction = delta.map(|value| value / length);
                let offset = length - target_length;
                let weight_start = inverse_masses[start].max(0.);
                let weight_end = inverse_masses[end].max(0.);
                let denominator = weight_start + weight_end;
                if denominator <= 1e-12 {
                    continue;
                }
                let scale = self.stiffness * offset / denominator;
                if let Some(position) = positions.get_mut(start) {
                    for axis in 0..3 {
                        position[axis] += direction[axis] * scale * weight_start;
                    }
                }
                if let Some(position) = positions.get_mut(end) {
                    for axis in 0..3 {
                        position[axis] -= direction[axis] * scale * weight_end;
                    }
                }
            }
        }
        Ok(())
    }
}
