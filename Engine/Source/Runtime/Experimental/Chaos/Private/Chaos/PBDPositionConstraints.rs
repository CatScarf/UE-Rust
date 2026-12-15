use ue_core::transform::FVector;

use crate::particle_handle::FPBDRigidParticles;

/// Position constraint container using swap-removal and direct target projection.
#[derive(Clone, Debug, Default)]
pub struct FPBDPositionConstraints {
    constrained_particles: Vec<usize>,
    targets: Vec<FVector>,
    enabled: Vec<bool>,
}

impl FPBDPositionConstraints {
    /// Construct an empty position constraint container.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the number of position constraints.
    pub fn num_constraints(&self) -> usize {
        self.targets.len()
    }

    /// Add a position constraint for a particle and return its index.
    pub fn add_constraint(&mut self, particle: usize, position: FVector) -> Result<usize, String> {
        if !position.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid position constraint target {position:?}"));
        }
        self.constrained_particles.push(particle);
        self.targets.push(position);
        self.enabled.push(true);
        Ok(self.targets.len() - 1)
    }

    /// Remove a constraint using swap removal to match the upstream container.
    pub fn remove_constraint(&mut self, index: usize) -> Result<(), String> {
        if index >= self.targets.len() {
            return Err(format!("Position constraint {index} does not exist"));
        }
        self.constrained_particles.swap_remove(index);
        self.targets.swap_remove(index);
        self.enabled.swap_remove(index);
        Ok(())
    }

    /// Return the target position of one constraint.
    pub fn get_constraint_position(&self, index: usize) -> Result<FVector, String> {
        self.targets
            .get(index)
            .copied()
            .ok_or_else(|| format!("Position constraint {index} does not exist"))
    }

    /// Replace the target position of one constraint.
    pub fn replace(&mut self, index: usize, position: FVector) -> Result<(), String> {
        if index >= self.targets.len() {
            return Err(format!("Position constraint {index} does not exist"));
        }
        if !position.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid position constraint target {position:?}"));
        }
        self.targets[index] = position;
        Ok(())
    }

    /// Enable or disable one position constraint.
    pub fn set_constraint_enabled(&mut self, index: usize, enabled: bool) -> Result<(), String> {
        if index >= self.enabled.len() {
            return Err(format!("Position constraint {index} does not exist"));
        }
        self.enabled[index] = enabled;
        Ok(())
    }

    /// Return the particle index of one constraint.
    pub fn get_particle(&self, index: usize) -> Result<usize, String> {
        self.constrained_particles
            .get(index)
            .copied()
            .ok_or_else(|| format!("Position constraint {index} does not exist"))
    }

    /// Apply position constraints by placing dynamic particles at their targets.
    pub fn apply_position_constraints(
        &self,
        particles: &mut FPBDRigidParticles,
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid position constraint time step {dt}"));
        }
        for _ in 0..iterations {
            for index in 0..self.targets.len() {
                if !self.enabled[index] {
                    continue;
                }
                let particle_index = self.constrained_particles[index];
                let particle = particles.get_mut(particle_index).ok_or_else(|| {
                    format!(
                        "Position constraint {index} references missing particle {particle_index}"
                    )
                })?;
                if particle.inverse_mass <= 0. {
                    continue;
                }
                particle.position = self.targets[index];
            }
        }
        particles
            .update_bounds()
            .map_err(|error| format!("Failed to update position constraint bounds: {error}"))?;
        Ok(())
    }
}
