use ue_core::transform::FVector;

/// Per-particle gravity rule with eight acceleration groups.
#[derive(Clone, Debug)]
pub struct FPerParticleGravity {
    accelerations: [FVector; 8],
}

impl Default for FPerParticleGravity {
    /// Construct gravity with the upstream default acceleration.
    fn default() -> Self {
        Self::new([0., 0., -980.665])
    }
}

impl FPerParticleGravity {
    /// Maximum number of gravity groups indexed by a particle.
    pub const MAX_GRAVITY_GROUPS: usize = 8;

    /// Construct gravity with one acceleration for all groups.
    pub fn new(acceleration: FVector) -> Self {
        Self {
            accelerations: [acceleration; Self::MAX_GRAVITY_GROUPS],
        }
    }

    /// Replace the acceleration for a gravity group.
    pub fn set_acceleration(
        &mut self,
        acceleration: FVector,
        group_index: usize,
    ) -> Result<(), String> {
        if group_index >= Self::MAX_GRAVITY_GROUPS
            || !acceleration.iter().all(|value| value.is_finite())
        {
            return Err(format!("Invalid gravity group {group_index}"));
        }
        self.accelerations[group_index] = acceleration;
        Ok(())
    }

    /// Return the acceleration for a gravity group.
    pub fn get_acceleration(&self, group_index: usize) -> Result<FVector, String> {
        self.accelerations
            .get(group_index)
            .copied()
            .ok_or_else(|| format!("Gravity group {group_index} is out of range"))
    }

    /// Add the group acceleration to a particle when gravity is enabled.
    pub fn apply(
        &self,
        gravity_enabled: bool,
        group_index: usize,
        acceleration: &mut FVector,
    ) -> Result<(), String> {
        if !gravity_enabled {
            return Ok(());
        }
        let group = self.get_acceleration(group_index)?;
        for axis in 0..3 {
            acceleration[axis] += group[axis];
        }
        Ok(())
    }
}
