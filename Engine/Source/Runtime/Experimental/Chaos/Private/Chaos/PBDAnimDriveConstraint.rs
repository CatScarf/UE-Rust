use ue_core::transform::FVector;

/// Anim drive constraint pulling simulated particles toward animation positions.
#[derive(Clone, Debug)]
pub struct FPBDAnimDriveConstraint {
    particle_offset: usize,
    particle_count: usize,
    animation_positions: Vec<FVector>,
    animation_velocities: Vec<FVector>,
    stiffness: f64,
    damping: f64,
}

impl FPBDAnimDriveConstraint {
    /// Construct an anim drive constraint from global animation arrays.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        animation_positions: Vec<FVector>,
        animation_velocities: Vec<FVector>,
        stiffness: f64,
        damping: f64,
    ) -> Result<Self, String> {
        if animation_positions.len() < particle_offset + particle_count
            || animation_velocities.len() < particle_offset + particle_count
        {
            return Err("Anim drive animation arrays are too short".into());
        }
        if !stiffness.is_finite()
            || !damping.is_finite()
            || stiffness < 0.
            || damping < 0.
            || stiffness > 1.
            || damping > 1.
        {
            return Err("Anim drive stiffness and damping must be fractions in [0, 1]".into());
        }
        Ok(Self {
            particle_offset,
            particle_count,
            animation_positions,
            animation_velocities,
            stiffness,
            damping,
        })
    }

    /// Return the configured anim drive stiffness fraction.
    pub fn get_stiffness(&self) -> f64 {
        self.stiffness
    }

    /// Return the configured anim drive damping fraction.
    pub fn get_damping(&self) -> f64 {
        self.damping
    }

    /// Replace the anim drive stiffness and damping fractions.
    pub fn set_properties(&mut self, stiffness: f64, damping: f64) -> Result<(), String> {
        if !stiffness.is_finite()
            || !damping.is_finite()
            || !(0. ..=1.).contains(&stiffness)
            || !(0. ..=1.).contains(&damping)
        {
            return Err("Anim drive stiffness and damping must be fractions in [0, 1]".into());
        }
        self.stiffness = stiffness;
        self.damping = damping;
        Ok(())
    }

    /// Apply the anim drive projections to the local particle range.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        previous_positions: &[FVector],
        inverse_masses: &[f64],
        dt: f64,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid anim drive time step {dt}"));
        }
        if positions.len() < self.particle_offset + self.particle_count
            || previous_positions.len() < self.particle_offset + self.particle_count
            || inverse_masses.len() < self.particle_offset + self.particle_count
        {
            return Err("Anim drive particle arrays are too short".into());
        }
        for local_index in 0..self.particle_count {
            let index = self.particle_offset + local_index;
            if inverse_masses[index] <= 0. {
                continue;
            }
            let animation_position = self.animation_positions[index];
            let animation_velocity = self.animation_velocities[index];
            let position = &mut positions[index];
            for axis in 0..3 {
                position[axis] -= self.stiffness * (position[axis] - animation_position[axis]);
            }
            let particle_displacement: FVector =
                std::array::from_fn(|axis| position[axis] - previous_positions[index][axis]);
            let relative_displacement: FVector = std::array::from_fn(|axis| {
                particle_displacement[axis] - animation_velocity[axis] * dt
            });
            for axis in 0..3 {
                position[axis] -= self.damping * relative_displacement[axis];
            }
        }
        Ok(())
    }
}
