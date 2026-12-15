use ue_core::transform::FVector;

use crate::particle_handle::FPBDRigidParticles;
use crate::pbd_suspension_constraint_types::{FPBDSuspensionResults, FPBDSuspensionSettings};

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Normalize a vector, returning None for degenerate inputs.
fn safe_normalize(value: FVector) -> Option<FVector> {
    let length = value[0].hypot(value[1]).hypot(value[2]);
    if !length.is_finite() || length <= 1e-12 {
        return None;
    }
    Some(value.map(|component| component / length))
}

/// Vehicle suspension constraint container and spring solver.
#[derive(Clone, Debug, Default)]
pub struct FPBDSuspensionConstraints {
    body_indices: Vec<usize>,
    ground_indices: Vec<Option<usize>>,
    settings: Vec<FPBDSuspensionSettings>,
    locations: Vec<FVector>,
    targets: Vec<FVector>,
    results: Vec<FPBDSuspensionResults>,
    enabled: Vec<bool>,
}

impl FPBDSuspensionConstraints {
    /// Construct an empty suspension constraint container.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one suspension constraint between a body and optional ground particle.
    pub fn add_constraint(
        &mut self,
        body_index: usize,
        ground_index: Option<usize>,
        settings: FPBDSuspensionSettings,
    ) -> usize {
        let index = self.settings.len();
        self.body_indices.push(body_index);
        self.ground_indices.push(ground_index);
        self.settings.push(settings);
        self.locations.push([0.; 3]);
        self.targets.push(settings.target);
        self.results.push(FPBDSuspensionResults::default());
        self.enabled.push(settings.enabled);
        index
    }

    /// Return the number of suspension constraints.
    pub fn num_constraints(&self) -> usize {
        self.settings.len()
    }

    /// Borrow one constraint's settings.
    pub fn get_settings(&self, index: usize) -> Result<&FPBDSuspensionSettings, String> {
        self.settings
            .get(index)
            .ok_or_else(|| format!("Suspension constraint {index} does not exist"))
    }

    /// Replace one constraint's settings and target.
    pub fn set_settings(
        &mut self,
        index: usize,
        settings: FPBDSuspensionSettings,
    ) -> Result<(), String> {
        if index >= self.settings.len() {
            return Err(format!("Suspension constraint {index} does not exist"));
        }
        self.settings[index] = settings;
        self.targets[index] = settings.target;
        self.enabled[index] = settings.enabled;
        Ok(())
    }

    /// Set the target attachment point of one constraint.
    pub fn set_target(&mut self, index: usize, target: FVector) -> Result<(), String> {
        if index >= self.targets.len() {
            return Err(format!("Suspension constraint {index} does not exist"));
        }
        if !target.iter().all(|value| value.is_finite()) {
            return Err("Suspension target must be finite".into());
        }
        self.targets[index] = target;
        Ok(())
    }

    /// Set the local body attachment position of one constraint.
    pub fn set_constraint_position(
        &mut self,
        index: usize,
        position: FVector,
    ) -> Result<(), String> {
        if index >= self.locations.len() {
            return Err(format!("Suspension constraint {index} does not exist"));
        }
        if !position.iter().all(|value| value.is_finite()) {
            return Err("Suspension constraint position must be finite".into());
        }
        self.locations[index] = position;
        Ok(())
    }

    /// Return the local body attachment position of one constraint.
    pub fn get_constraint_position(&self, index: usize) -> Result<FVector, String> {
        self.locations
            .get(index)
            .copied()
            .ok_or_else(|| format!("Suspension constraint {index} does not exist"))
    }

    /// Enable or disable one suspension constraint.
    pub fn set_constraint_enabled(&mut self, index: usize, enabled: bool) -> Result<(), String> {
        if index >= self.enabled.len() {
            return Err(format!("Suspension constraint {index} does not exist"));
        }
        self.enabled[index] = enabled;
        Ok(())
    }

    /// Report whether one suspension constraint is enabled.
    pub fn is_constraint_enabled(&self, index: usize) -> Result<bool, String> {
        self.enabled
            .get(index)
            .copied()
            .ok_or_else(|| format!("Suspension constraint {index} does not exist"))
    }

    /// Borrow one constraint's last solve results.
    pub fn get_results(&self, index: usize) -> Result<&FPBDSuspensionResults, String> {
        self.results
            .get(index)
            .ok_or_else(|| format!("Suspension constraint {index} does not exist"))
    }

    /// Solve every enabled suspension constraint for the requested iterations.
    pub fn solve(
        &mut self,
        particles: &mut FPBDRigidParticles,
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid suspension time step {dt}"));
        }
        if iterations == 0 {
            return Err("Suspension iterations must be positive".into());
        }
        for result in &mut self.results {
            result.reset();
        }
        for _ in 0..iterations {
            for index in 0..self.settings.len() {
                if !self.enabled[index] {
                    continue;
                }
                self.solve_constraint(particles, index, dt)?;
            }
        }
        particles
            .update_bounds()
            .map_err(|error| format!("Failed to update suspension bounds: {error}"))?;
        Ok(())
    }

    /// Solve one suspension constraint pass.
    fn solve_constraint(
        &mut self,
        particles: &mut FPBDRigidParticles,
        index: usize,
        dt: f64,
    ) -> Result<(), String> {
        let body_index = self.body_indices[index];
        let ground_index = self.ground_indices[index];
        let settings = self.settings[index];
        let target = self.targets[index];
        let location = self.locations[index];
        let (body_position, body_rotation) = {
            let body = particles
                .get(body_index)
                .ok_or_else(|| format!("Missing suspension body particle {body_index}"))?;
            (body.position, body.rotation)
        };
        let constraint_position: FVector = {
            let offset = body_rotation.rotate(location);
            std::array::from_fn(|axis| body_position[axis] + offset[axis])
        };
        let axis = safe_normalize(body_rotation.rotate(settings.axis))
            .ok_or("Suspension axis is degenerate")?;
        let delta: FVector =
            std::array::from_fn(|axis_index| target[axis_index] - constraint_position[axis_index]);
        let length = dot(delta, axis);
        let (body_velocity, ground_velocity, body_inverse_mass, ground_inverse_mass) = {
            let body = particles
                .get(body_index)
                .ok_or_else(|| format!("Missing suspension body particle {body_index}"))?;
            let ground_velocity = match ground_index {
                Some(ground) => {
                    let particle = particles
                        .get(ground)
                        .ok_or_else(|| format!("Missing suspension ground particle {ground}"))?;
                    particle.velocity_at(constraint_position)
                }
                None => [0.; 3],
            };
            (
                body.velocity_at(constraint_position),
                ground_velocity,
                body.inverse_mass,
                ground_index
                    .and_then(|ground| particles.get(ground))
                    .map(|particle| particle.inverse_mass)
                    .unwrap_or(0.),
            )
        };
        let relative_velocity: FVector = std::array::from_fn(|axis_index| {
            body_velocity[axis_index] - ground_velocity[axis_index]
        });
        let axis_velocity = dot(relative_velocity, axis);
        let spring_force = settings.spring_stiffness * (settings.spring_preload - length)
            - settings.spring_damping * axis_velocity;
        let spring_impulse = axis.map(|value| value * spring_force * dt);
        let mut hardstop_impulse = [0.; 3];
        if settings.max_length > settings.min_length {
            if length > settings.max_length {
                let error = length - settings.max_length;
                let force = (settings.hardstop_stiffness * error
                    - settings.hardstop_velocity_compensation * axis_velocity)
                    .max(0.);
                hardstop_impulse = axis.map(|value| value * force * dt);
            } else if length < settings.min_length {
                let error = settings.min_length - length;
                let force = (settings.hardstop_stiffness * error
                    + settings.hardstop_velocity_compensation * axis_velocity)
                    .max(0.);
                hardstop_impulse = axis.map(|value| -value * force * dt);
            }
        }
        self.apply_pair_impulse(
            particles,
            body_index,
            ground_index,
            spring_impulse,
            constraint_position,
        )?;
        if body_inverse_mass + ground_inverse_mass > 1e-12
            && hardstop_impulse.iter().any(|v| *v != 0.)
        {
            self.apply_pair_impulse(
                particles,
                body_index,
                ground_index,
                hardstop_impulse,
                constraint_position,
            )?;
        }
        let result = &mut self.results[index];
        result.length = length;
        for axis_index in 0..3 {
            result.net_push_out[axis_index] += spring_impulse[axis_index];
            result.hard_stop_net_push_out[axis_index] += hardstop_impulse[axis_index];
            result.hard_stop_net_impulse[axis_index] += hardstop_impulse[axis_index];
        }
        Ok(())
    }

    /// Apply an impulse at a point to the body and the opposite ground particle.
    fn apply_pair_impulse(
        &self,
        particles: &mut FPBDRigidParticles,
        body_index: usize,
        ground_index: Option<usize>,
        impulse: FVector,
        point: FVector,
    ) -> Result<(), String> {
        if let Some(body) = particles.get_mut(body_index) {
            body.apply_impulse_at(impulse, point)
                .map_err(|error| format!("Suspension body impulse failed: {error}"))?;
        }
        if let Some(ground) = ground_index
            && let Some(particle) = particles.get_mut(ground)
        {
            particle
                .apply_impulse_at(impulse.map(|value| -value), point)
                .map_err(|error| format!("Suspension ground impulse failed: {error}"))?;
        }
        Ok(())
    }
}
