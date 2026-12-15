use ue_core::transform::FVector;

/// Spherical inflation constraint keeping particles inside animated spheres.
#[derive(Clone, Debug)]
pub struct FPBDSphericalConstraint {
    animation_positions: Vec<FVector>,
    sphere_radii: Vec<f64>,
    max_distance_base: f64,
    max_distance_range: f64,
    particle_offset: usize,
    particle_count: usize,
    scale: f64,
}

impl FPBDSphericalConstraint {
    /// Construct spherical constraints from animation centers and radii.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        animation_positions: Vec<FVector>,
        max_distance_base: f64,
        max_distance_range: f64,
        sphere_radii: Vec<f64>,
    ) -> Result<Self, String> {
        if animation_positions.len() < particle_offset + particle_count
            || sphere_radii.len() < particle_count
        {
            return Err("Spherical constraint arrays are too short".into());
        }
        if animation_positions
            .iter()
            .any(|position| position.iter().any(|value| !value.is_finite()))
            || !max_distance_base.is_finite()
            || !max_distance_range.is_finite()
            || sphere_radii.iter().any(|radius| !radius.is_finite())
        {
            return Err("Spherical constraint inputs must be finite".into());
        }
        Ok(Self {
            animation_positions,
            sphere_radii,
            max_distance_base,
            max_distance_range,
            particle_offset,
            particle_count,
            scale: 1.,
        })
    }

    /// Replace the spherical constraint scale factor.
    pub fn set_scale(&mut self, scale: f64) -> Result<(), String> {
        if !scale.is_finite() || scale < 0. {
            return Err(format!("Invalid spherical constraint scale {scale}"));
        }
        self.scale = scale;
        Ok(())
    }

    /// Return the spherical constraint scale factor.
    pub fn get_scale(&self) -> f64 {
        self.scale
    }

    /// Borrow the animation center positions.
    pub fn get_animation_positions(&self) -> &[FVector] {
        &self.animation_positions
    }

    /// Return the sphere radius for one local particle index.
    pub fn get_radius(&self, local_index: usize) -> Result<f64, String> {
        let radius = self
            .sphere_radii
            .get(local_index)
            .ok_or_else(|| format!("Sphere radius index {local_index} is out of range"))?;
        Ok((self.max_distance_base + self.max_distance_range * radius) * self.scale)
    }

    /// Apply spherical inflation projections to the particle positions.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid spherical constraint time step {dt}"));
        }
        if positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("Spherical constraint particle arrays are too small".into());
        }
        for _ in 0..iterations {
            for local_index in 0..self.particle_count {
                let index = self.particle_offset + local_index;
                if inverse_masses[index] <= 0. {
                    continue;
                }
                let center = self.animation_positions[index];
                let offset: FVector =
                    std::array::from_fn(|axis| positions[index][axis] - center[axis]);
                let distance = offset[0].hypot(offset[1]).hypot(offset[2]);
                let radius = self.get_radius(local_index)?;
                if distance <= radius || distance <= 1e-12 {
                    continue;
                }
                for axis in 0..3 {
                    positions[index][axis] = center[axis] + offset[axis] / distance * radius;
                }
            }
        }
        Ok(())
    }
}
