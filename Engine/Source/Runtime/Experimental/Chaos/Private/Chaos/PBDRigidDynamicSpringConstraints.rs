use ue_core::transform::FVector;

use crate::particle_handle::FPBDRigidParticles;

/// Dynamic spring constraints maintained between pairs of rigid particles.
#[derive(Clone, Debug)]
pub struct FPBDRigidDynamicSpringConstraints {
    constraints: Vec<[usize; 2]>,
    rest_lengths: Vec<f64>,
    creation_threshold: f64,
    max_springs: i32,
    stiffness: f64,
}

impl Default for FPBDRigidDynamicSpringConstraints {
    /// Construct an empty dynamic spring container with upstream defaults.
    fn default() -> Self {
        Self {
            constraints: Vec::new(),
            rest_lengths: Vec::new(),
            creation_threshold: 0.,
            max_springs: 0,
            stiffness: 1.,
        }
    }
}

impl FPBDRigidDynamicSpringConstraints {
    /// Construct an empty dynamic spring constraint container.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a spring between two particle indices.
    pub fn add_constraint(&mut self, particle0: usize, particle1: usize) -> Result<usize, String> {
        if particle0 == particle1 {
            return Err("Dynamic spring requires two distinct particles".into());
        }
        if self.max_springs > 0 && self.constraints.len() >= self.max_springs as usize {
            return Err("Dynamic spring maximum count reached".into());
        }
        if self
            .constraints
            .iter()
            .any(|pair| pair[0] == particle0 && pair[1] == particle1)
        {
            return Err("Dynamic spring already exists".into());
        }
        self.constraints.push([particle0, particle1]);
        self.rest_lengths.push(0.);
        Ok(self.constraints.len() - 1)
    }

    /// Remove a constraint using swap removal to match the upstream container.
    pub fn remove_constraint(&mut self, index: usize) -> Result<(), String> {
        if index >= self.constraints.len() {
            return Err(format!("Dynamic spring constraint {index} does not exist"));
        }
        self.constraints.swap_remove(index);
        self.rest_lengths.swap_remove(index);
        Ok(())
    }

    /// Set the distance threshold used to create dynamic springs.
    pub fn set_creation_threshold(&mut self, threshold: f64) -> Result<(), String> {
        if !threshold.is_finite() || threshold < 0. {
            return Err(format!(
                "Invalid dynamic spring creation threshold {threshold}"
            ));
        }
        self.creation_threshold = threshold;
        Ok(())
    }

    /// Return the dynamic spring creation threshold.
    pub fn get_creation_threshold(&self) -> f64 {
        self.creation_threshold
    }

    /// Set the maximum number of dynamic springs; zero disables the limit.
    pub fn set_max_springs(&mut self, max_springs: i32) -> Result<(), String> {
        if max_springs < 0 {
            return Err(format!(
                "Invalid dynamic spring maximum count {max_springs}"
            ));
        }
        self.max_springs = max_springs;
        Ok(())
    }

    /// Return the maximum number of dynamic springs.
    pub fn get_max_springs(&self) -> i32 {
        self.max_springs
    }

    /// Return the number of dynamic spring constraints.
    pub fn num_constraints(&self) -> usize {
        self.constraints.len()
    }

    /// Return the particle pair of one constraint.
    pub fn get_constrained_particles(&self, index: usize) -> Result<[usize; 2], String> {
        self.constraints
            .get(index)
            .copied()
            .ok_or_else(|| format!("Dynamic spring constraint {index} does not exist"))
    }

    /// Set the explicit rest length of one spring.
    pub fn set_rest_length(&mut self, index: usize, rest_length: f64) -> Result<(), String> {
        if !rest_length.is_finite() || rest_length < 0. {
            return Err(format!("Invalid dynamic spring rest length {rest_length}"));
        }
        let slot = self
            .rest_lengths
            .get_mut(index)
            .ok_or_else(|| format!("Dynamic spring constraint {index} does not exist"))?;
        *slot = rest_length;
        Ok(())
    }

    /// Replace the spring stiffness fraction.
    pub fn set_stiffness(&mut self, stiffness: f64) -> Result<(), String> {
        if !stiffness.is_finite() || stiffness < 0. {
            return Err(format!("Invalid dynamic spring stiffness {stiffness}"));
        }
        self.stiffness = stiffness.clamp(0., 1.);
        Ok(())
    }

    /// Apply distance spring projections between constrained rigid particles.
    pub fn apply_constraints(
        &mut self,
        particles: &mut FPBDRigidParticles,
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid dynamic spring time step {dt}"));
        }
        for _ in 0..iterations {
            for index in 0..self.constraints.len() {
                let [a, b] = self.constraints[index];
                let (position_a, position_b, inverse_mass_a, inverse_mass_b) = {
                    let particle_a = particles
                        .get(a)
                        .ok_or_else(|| format!("Dynamic spring references missing particle {a}"))?;
                    let particle_b = particles
                        .get(b)
                        .ok_or_else(|| format!("Dynamic spring references missing particle {b}"))?;
                    (
                        particle_a.position,
                        particle_b.position,
                        particle_a.inverse_mass,
                        particle_b.inverse_mass,
                    )
                };
                let delta: FVector =
                    std::array::from_fn(|axis| position_b[axis] - position_a[axis]);
                let length = delta[0].hypot(delta[1]).hypot(delta[2]);
                if length <= 1e-12 {
                    continue;
                }
                if self.rest_lengths[index] <= 0. {
                    self.rest_lengths[index] = length;
                }
                let direction = delta.map(|value| value / length);
                let denominator = inverse_mass_a + inverse_mass_b;
                if denominator <= 1e-12 {
                    continue;
                }
                let error = length - self.rest_lengths[index];
                let scale = error * self.stiffness / denominator;
                if let Some(particle) = particles.get_mut(a) {
                    for axis in 0..3 {
                        particle.position[axis] += direction[axis] * scale * inverse_mass_a;
                    }
                }
                if let Some(particle) = particles.get_mut(b) {
                    for axis in 0..3 {
                        particle.position[axis] -= direction[axis] * scale * inverse_mass_b;
                    }
                }
            }
        }
        particles
            .update_bounds()
            .map_err(|error| format!("Failed to update dynamic spring bounds: {error}"))?;
        Ok(())
    }
}
