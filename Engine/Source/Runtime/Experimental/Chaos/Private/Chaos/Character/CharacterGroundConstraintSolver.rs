use ue_core::transform::FVector;

use crate::character_ground_constraint::FCharacterGroundConstraint;
use crate::particle_handle::{FPBDRigidParticle, FPBDRigidParticles};

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Cross product of two vectors.
fn cross(left: FVector, right: FVector) -> FVector {
    [
        left[1] * right[2] - left[2] * right[1],
        left[2] * right[0] - left[0] * right[2],
        left[0] * right[1] - left[1] * right[0],
    ]
}

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Normalize a vector, returning zero for degenerate inputs.
fn safe_normalize(value: FVector) -> FVector {
    let length = magnitude(value);
    if length > 1e-12 {
        value.map(|component| component / length)
    } else {
        [0.; 3]
    }
}

/// Project a vector onto a plane with the supplied unit normal.
fn project_onto_plane(vector: FVector, plane_normal: FVector) -> FVector {
    let along = dot(vector, plane_normal);
    std::array::from_fn(|axis| vector[axis] - plane_normal[axis] * along)
}

/// Clamp a vector magnitude while keeping its direction.
fn clamp_magnitude(vector: FVector, max: f64) -> FVector {
    let length = magnitude(vector);
    if length > max && length > 1e-12 {
        vector.map(|value| value * max / length)
    } else {
        vector
    }
}

/// Multiply a 3x3 inverse inertia matrix by a vector.
fn matrix_vector(matrix: [[f64; 3]; 3], vector: FVector) -> FVector {
    std::array::from_fn(|row| {
        matrix[row][0] * vector[0] + matrix[row][1] * vector[1] + matrix[row][2] * vector[2]
    })
}

/// Compute the effective angular mass term for a contact arm and direction.
fn angular_mass_term(inverse_inertia: [[f64; 3]; 3], arm: FVector, direction: FVector) -> f64 {
    let lever = cross(arm, direction);
    dot(lever, matrix_vector(inverse_inertia, lever))
}

/// Apply a pure angular impulse to one rigid particle.
fn apply_angular_impulse(particle: &mut FPBDRigidParticle, torque_impulse: FVector) {
    if !particle.is_dynamic() {
        return;
    }
    let change = matrix_vector(particle.world_inverse_inertia(), torque_impulse);
    for axis in 0..3 {
        particle.angular_velocity[axis] += change[axis];
    }
    particle.wake();
}

/// Solver state for character ground constraints.
#[derive(Clone, Debug)]
pub struct FCharacterGroundConstraintSolver {
    iterations: usize,
    linear_impulse: FVector,
    angular_impulse: FVector,
}

impl Default for FCharacterGroundConstraintSolver {
    /// Construct a solver with one iteration and zero impulses.
    fn default() -> Self {
        Self {
            iterations: 1,
            linear_impulse: [0.; 3],
            angular_impulse: [0.; 3],
        }
    }
}

impl FCharacterGroundConstraintSolver {
    /// Construct a solver with an explicit positive iteration count.
    pub fn new(iterations: usize) -> Result<Self, String> {
        if iterations == 0 {
            return Err("Character ground solver iterations must be positive".into());
        }
        Ok(Self {
            iterations,
            ..Self::default()
        })
    }

    /// Reset accumulated solver impulses.
    pub fn reset(&mut self) {
        self.linear_impulse = [0.; 3];
        self.angular_impulse = [0.; 3];
    }

    /// Return the accumulated linear solver force over the time step.
    pub fn get_linear_impulse(&self, dt: f64) -> FVector {
        if dt > 1e-9 {
            self.linear_impulse.map(|value| value / dt)
        } else {
            [0.; 3]
        }
    }

    /// Return the accumulated angular solver force over the time step.
    pub fn get_angular_impulse(&self, dt: f64) -> FVector {
        if dt > 1e-9 {
            self.angular_impulse.map(|value| value / dt)
        } else {
            [0.; 3]
        }
    }

    /// Solve every character ground constraint for the configured iterations.
    pub fn solve_constraints(
        &mut self,
        particles: &mut FPBDRigidParticles,
        constraints: &[FCharacterGroundConstraint],
        dt: f64,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid character ground time step {dt}"));
        }
        self.reset();
        for _ in 0..self.iterations {
            for constraint in constraints {
                self.solve_constraint(particles, constraint, dt)?;
            }
        }
        particles
            .update_bounds()
            .map_err(|error| format!("Failed to update character ground bounds: {error}"))?;
        Ok(())
    }

    /// Apply one Gauss-Seidel pass of one character ground constraint.
    fn solve_constraint(
        &mut self,
        particles: &mut FPBDRigidParticles,
        constraint: &FCharacterGroundConstraint,
        dt: f64,
    ) -> Result<(), String> {
        let character_index = constraint.character_index;
        let ground_index = constraint.ground_index;
        let settings = constraint.settings;
        let data = constraint.dynamic_data;
        let character_state = {
            let character = particles
                .get(character_index)
                .ok_or_else(|| format!("Missing character particle {character_index}"))?;
            (
                character.position,
                character.rotation,
                character.inverse_mass,
                character.world_inverse_inertia(),
            )
        };
        let (
            character_position,
            character_rotation,
            character_inverse_mass,
            character_inverse_inertia,
        ) = character_state;
        if character_inverse_mass <= 0. {
            return Ok(());
        }
        if data.ground_distance > settings.assumed_on_ground_height {
            return Ok(());
        }
        let normal = safe_normalize(data.ground_normal);
        let vertical_axis = safe_normalize(settings.vertical_axis);
        if magnitude(normal) <= 1e-9 || magnitude(vertical_axis) <= 1e-9 {
            return Err("Character ground constraint has a degenerate axis".into());
        }
        let (ground_position, ground_inverse_mass, ground_inverse_inertia) = match ground_index {
            Some(index) => {
                let ground = particles
                    .get(index)
                    .ok_or_else(|| format!("Missing ground particle {index}"))?;
                (
                    ground.position,
                    ground.inverse_mass,
                    ground.world_inverse_inertia(),
                )
            }
            None => ([0.; 3], 0., [[0.; 3]; 3]),
        };
        let contact: FVector = std::array::from_fn(|axis| {
            character_position[axis] - normal[axis] * data.ground_distance
        });
        let character_arm: FVector =
            std::array::from_fn(|axis| contact[axis] - character_position[axis]);
        let ground_arm: FVector = std::array::from_fn(|axis| contact[axis] - ground_position[axis]);
        let (character_velocity, ground_velocity, angular_terms) = {
            let character = particles
                .get(character_index)
                .ok_or_else(|| format!("Missing character particle {character_index}"))?;
            let (ground_velocity, ground_inertia_vertical) = match ground_index {
                Some(index) => {
                    let ground = particles
                        .get(index)
                        .ok_or_else(|| format!("Missing ground particle {index}"))?;
                    (ground.velocity_at(contact), ground_inverse_inertia)
                }
                None => ([0.; 3], [[0.; 3]; 3]),
            };
            (
                character.velocity_at(contact),
                ground_velocity,
                (character_inverse_inertia, ground_inertia_vertical),
            )
        };
        let (char_inv_i, ground_inv_i) = angular_terms;
        let relative_velocity: FVector =
            std::array::from_fn(|axis| character_velocity[axis] - ground_velocity[axis]);
        let normal_velocity = dot(relative_velocity, normal);
        let desired_normal_velocity = (settings.target_height - data.ground_distance) / dt;
        let normal_denominator = character_inverse_mass
            + ground_inverse_mass
            + angular_mass_term(char_inv_i, character_arm, normal)
            + angular_mass_term(ground_inv_i, ground_arm, normal);
        if normal_denominator > 1e-12 {
            let damping = 1. / (1. + settings.damping_factor * dt);
            let impulse =
                (desired_normal_velocity - normal_velocity) / normal_denominator * damping;
            let impulse_world = normal.map(|value| value * impulse);
            self.apply_pair_impulse(
                particles,
                character_index,
                ground_index,
                impulse_world,
                contact,
            )?;
            for axis in 0..3 {
                self.linear_impulse[axis] += impulse_world[axis];
            }
        }
        let cos_slope = dot(normal, vertical_axis);
        let walkable = cos_slope >= settings.cos_max_walkable_slope_angle;
        let radial_limit = if walkable {
            settings.radial_force_limit
        } else {
            settings.friction_force_limit
        } * dt;
        let target_tangent = project_onto_plane(data.target_delta_position, normal);
        let target_velocity =
            target_tangent.map(|value| value / dt * settings.radial_force_motion_target_scaling);
        let current_tangent = project_onto_plane(relative_velocity, normal);
        let delta_velocity: FVector =
            std::array::from_fn(|axis| target_velocity[axis] - current_tangent[axis]);
        let delta_speed = magnitude(delta_velocity);
        if delta_speed > 1e-9 && radial_limit > 0. {
            let direction = delta_velocity.map(|value| value / delta_speed);
            let denominator = character_inverse_mass
                + ground_inverse_mass
                + angular_mass_term(char_inv_i, character_arm, direction)
                + angular_mass_term(ground_inv_i, ground_arm, direction);
            if denominator > 1e-12 {
                let impulse_world = direction.map(|value| value * (delta_speed / denominator));
                let impulse_world = clamp_magnitude(impulse_world, radial_limit);
                self.apply_pair_impulse(
                    particles,
                    character_index,
                    ground_index,
                    impulse_world,
                    contact,
                )?;
                for axis in 0..3 {
                    self.linear_impulse[axis] += impulse_world[axis];
                }
            }
        }
        let character_omega = particles
            .get(character_index)
            .ok_or("Missing character particle")?
            .angular_velocity;
        let ground_omega = match ground_index {
            Some(index) => {
                particles
                    .get(index)
                    .ok_or("Missing ground particle")?
                    .angular_velocity
            }
            None => [0.; 3],
        };
        let current_twist = dot(character_omega, vertical_axis) - dot(ground_omega, vertical_axis);
        let desired_twist = data.target_delta_facing / dt;
        let twist_inverse_inertia = dot(vertical_axis, matrix_vector(char_inv_i, vertical_axis))
            + dot(vertical_axis, matrix_vector(ground_inv_i, vertical_axis));
        if twist_inverse_inertia > 1e-12 {
            let torque_impulse = ((desired_twist - current_twist) / twist_inverse_inertia).clamp(
                -settings.twist_torque_limit * dt,
                settings.twist_torque_limit * dt,
            );
            let torque_world = vertical_axis.map(|value| value * torque_impulse);
            if let Some(character) = particles.get_mut(character_index) {
                apply_angular_impulse(character, torque_world);
            }
            if let Some(index) = ground_index
                && let Some(ground) = particles.get_mut(index)
            {
                apply_angular_impulse(ground, torque_world.map(|value| -value));
            }
            for axis in 0..3 {
                self.angular_impulse[axis] += torque_world[axis];
            }
        }
        let character_up = character_rotation.rotate(vertical_axis);
        let upright_error = cross(character_up, vertical_axis);
        let upright_angle = magnitude(upright_error);
        if upright_angle > 1e-9 {
            let axis = upright_error.map(|value| value / upright_angle);
            let inverse_inertia = dot(axis, matrix_vector(char_inv_i, axis));
            if inverse_inertia > 1e-12 {
                let current = dot(character_omega, axis) - dot(ground_omega, axis);
                let torque_impulse = ((upright_angle / dt - current) / inverse_inertia).clamp(
                    -settings.swing_torque_limit * dt,
                    settings.swing_torque_limit * dt,
                );
                let torque_world = axis.map(|value| value * torque_impulse);
                if let Some(character) = particles.get_mut(character_index) {
                    apply_angular_impulse(character, torque_world);
                }
                for axis in 0..3 {
                    self.angular_impulse[axis] += torque_world[axis];
                }
            }
        }
        Ok(())
    }

    /// Apply a linear impulse at a world point to the character and opposite ground.
    fn apply_pair_impulse(
        &mut self,
        particles: &mut FPBDRigidParticles,
        character_index: usize,
        ground_index: Option<usize>,
        impulse: FVector,
        point: FVector,
    ) -> Result<(), String> {
        if let Some(character) = particles.get_mut(character_index) {
            character
                .apply_impulse_at(impulse, point)
                .map_err(|error| format!("Failed to impulse character: {error}"))?;
        }
        if let Some(index) = ground_index
            && let Some(ground) = particles.get_mut(index)
        {
            ground
                .apply_impulse_at(impulse.map(|value| -value), point)
                .map_err(|error| format!("Failed to impulse ground: {error}"))?;
        }
        Ok(())
    }
}
