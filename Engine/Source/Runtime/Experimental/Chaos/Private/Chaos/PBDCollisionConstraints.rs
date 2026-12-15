use ue_core::transform::FVector;

use crate::particle_handle::FPBDRigidParticles;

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

/// Compute the effective angular mass term at a contact arm.
fn angular_mass_term(inverse_inertia: [[f64; 3]; 3], arm: FVector, direction: FVector) -> f64 {
    let lever = cross(arm, direction);
    let rotated = [
        inverse_inertia[0][0] * lever[0]
            + inverse_inertia[0][1] * lever[1]
            + inverse_inertia[0][2] * lever[2],
        inverse_inertia[1][0] * lever[0]
            + inverse_inertia[1][1] * lever[1]
            + inverse_inertia[1][2] * lever[2],
        inverse_inertia[2][0] * lever[0]
            + inverse_inertia[2][1] * lever[1]
            + inverse_inertia[2][2] * lever[2],
    ];
    dot(lever, rotated)
}

/// One point collision constraint between two rigid particles.
#[derive(Clone, Copy, Debug)]
pub struct FPBDCollisionConstraint {
    pub particle: [usize; 2],
    pub normal: FVector,
    pub contact_point: FVector,
    pub phi: f64,
    pub friction: f64,
    pub restitution: f64,
    pub enabled: bool,
}

impl FPBDCollisionConstraint {
    /// Construct a collision constraint with a normalized contact normal.
    pub fn new(
        particle0: usize,
        particle1: usize,
        normal: FVector,
        contact_point: FVector,
        phi: f64,
    ) -> Result<Self, String> {
        if particle0 == particle1 {
            return Err("Collision constraint requires two distinct particles".into());
        }
        if !normal.iter().all(|value| value.is_finite())
            || !contact_point.iter().all(|value| value.is_finite())
            || !phi.is_finite()
        {
            return Err("Collision constraint requires finite geometry".into());
        }
        let length = normal[0].hypot(normal[1]).hypot(normal[2]);
        if length <= 1e-12 {
            return Err("Collision constraint normal is degenerate".into());
        }
        Ok(Self {
            particle: [particle0, particle1],
            normal: normal.map(|value| value / length),
            contact_point,
            phi,
            friction: 0.5,
            restitution: 0.,
            enabled: true,
        })
    }

    /// Return the particle index for slot zero or one.
    pub fn get_particle(&self, slot: usize) -> Result<usize, String> {
        self.particle
            .get(slot)
            .copied()
            .ok_or_else(|| format!("Collision particle slot {slot} is invalid"))
    }

    /// Return the signed separation.
    pub fn get_phi(&self) -> f64 {
        self.phi
    }

    /// Replace the signed separation.
    pub fn set_phi(&mut self, phi: f64) -> Result<(), String> {
        if !phi.is_finite() {
            return Err("Collision separation must be finite".into());
        }
        self.phi = phi;
        Ok(())
    }

    /// Return the contact normal.
    pub fn get_normal(&self) -> FVector {
        self.normal
    }

    /// Return the contact point.
    pub fn get_contact_point(&self) -> FVector {
        self.contact_point
    }

    /// Enable or disable this collision constraint.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Report whether this constraint is enabled.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}

/// Container and sequential impulse solver for point collision constraints.
#[derive(Clone, Debug, Default)]
pub struct FPBDCollisionConstraints {
    constraints: Vec<FPBDCollisionConstraint>,
}

impl FPBDCollisionConstraints {
    /// Construct an empty collision constraint container.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one collision constraint and return its index.
    pub fn add_constraint(
        &mut self,
        particle0: usize,
        particle1: usize,
        normal: FVector,
        contact_point: FVector,
        phi: f64,
    ) -> Result<usize, String> {
        let constraint =
            FPBDCollisionConstraint::new(particle0, particle1, normal, contact_point, phi)?;
        self.constraints.push(constraint);
        Ok(self.constraints.len() - 1)
    }

    /// Add a fully configured collision constraint instance.
    pub fn add_constraint_instance(&mut self, constraint: FPBDCollisionConstraint) -> usize {
        self.constraints.push(constraint);
        self.constraints.len() - 1
    }
    /// Return the number of collision constraints.
    pub fn num_constraints(&self) -> usize {
        self.constraints.len()
    }

    /// Borrow one constraint by index.
    pub fn get_constraint(&self, index: usize) -> Result<&FPBDCollisionConstraint, String> {
        self.constraints
            .get(index)
            .ok_or_else(|| format!("Collision constraint {index} does not exist"))
    }

    /// Borrow every collision constraint.
    pub fn get_constraints(&self) -> &[FPBDCollisionConstraint] {
        &self.constraints
    }

    /// Remove every collision constraint.
    pub fn clear(&mut self) {
        self.constraints.clear();
    }

    /// Solve all collision constraints for the requested iteration count.
    pub fn solve(
        &mut self,
        particles: &mut FPBDRigidParticles,
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. || iterations == 0 {
            return Err(
                "Collision solver requires a positive time step and iteration count".into(),
            );
        }
        for _ in 0..iterations {
            for constraint in &mut self.constraints {
                if !constraint.enabled {
                    continue;
                }
                Self::solve_constraint(particles, constraint)?;
            }
        }
        particles
            .update_bounds()
            .map_err(|error| format!("Failed to update collision bounds: {error}"))?;
        Ok(())
    }

    /// Apply one positional and velocity pass of one collision constraint.
    fn solve_constraint(
        particles: &mut FPBDRigidParticles,
        constraint: &mut FPBDCollisionConstraint,
    ) -> Result<(), String> {
        let a = constraint.particle[0];
        let b = constraint.particle[1];
        let (position_a, position_b, inverse_mass_a, inverse_mass_b) = {
            let particle_a = particles
                .get(a)
                .ok_or_else(|| format!("Missing collision particle {a}"))?;
            let particle_b = particles
                .get(b)
                .ok_or_else(|| format!("Missing collision particle {b}"))?;
            (
                particle_a.position,
                particle_b.position,
                particle_a.inverse_mass,
                particle_b.inverse_mass,
            )
        };
        let penetration = (-constraint.phi).max(0.);
        if penetration > 0. {
            let denominator = inverse_mass_a + inverse_mass_b;
            if denominator > 1e-12 {
                let correction = penetration * 0.8 / denominator;
                if let Some(particle) = particles.get_mut(a) {
                    for axis in 0..3 {
                        particle.position[axis] -=
                            constraint.normal[axis] * correction * inverse_mass_a;
                    }
                }
                if let Some(particle) = particles.get_mut(b) {
                    for axis in 0..3 {
                        particle.position[axis] +=
                            constraint.normal[axis] * correction * inverse_mass_b;
                    }
                }
                constraint.phi += penetration * 0.8;
            }
        }
        let (velocity_a, velocity_b, inverse_inertia_a, inverse_inertia_b) = {
            let particle_a = particles
                .get(a)
                .ok_or_else(|| format!("Missing collision particle {a}"))?;
            let particle_b = particles
                .get(b)
                .ok_or_else(|| format!("Missing collision particle {b}"))?;
            (
                particle_a.velocity_at(constraint.contact_point),
                particle_b.velocity_at(constraint.contact_point),
                particle_a.world_inverse_inertia(),
                particle_b.world_inverse_inertia(),
            )
        };
        let arm_a: FVector =
            std::array::from_fn(|axis| constraint.contact_point[axis] - position_a[axis]);
        let arm_b: FVector =
            std::array::from_fn(|axis| constraint.contact_point[axis] - position_b[axis]);
        let relative: FVector = std::array::from_fn(|axis| velocity_b[axis] - velocity_a[axis]);
        let normal_velocity = dot(relative, constraint.normal);
        if normal_velocity < 0. {
            let denominator = inverse_mass_a
                + inverse_mass_b
                + angular_mass_term(inverse_inertia_a, arm_a, constraint.normal)
                + angular_mass_term(inverse_inertia_b, arm_b, constraint.normal);
            if denominator > 1e-12 {
                let impulse = -(1. + constraint.restitution) * normal_velocity / denominator;
                let impulse_world = constraint.normal.map(|value| value * impulse);
                Self::apply_pair_impulse(particles, a, b, impulse_world, constraint.contact_point)?;
                let tangent: FVector = std::array::from_fn(|axis| {
                    relative[axis] - constraint.normal[axis] * normal_velocity
                });
                let tangent_length = tangent[0].hypot(tangent[1]).hypot(tangent[2]);
                if tangent_length > 1e-12 && constraint.friction > 0. {
                    let direction = tangent.map(|value| value / tangent_length);
                    let tangent_denominator = inverse_mass_a
                        + inverse_mass_b
                        + angular_mass_term(inverse_inertia_a, arm_a, direction)
                        + angular_mass_term(inverse_inertia_b, arm_b, direction);
                    if tangent_denominator > 1e-12 {
                        let tangent_impulse = (-dot(relative, direction) / tangent_denominator)
                            .clamp(
                                -constraint.friction * impulse,
                                constraint.friction * impulse,
                            );
                        let tangent_world = direction.map(|value| value * tangent_impulse);
                        Self::apply_pair_impulse(
                            particles,
                            a,
                            b,
                            tangent_world,
                            constraint.contact_point,
                        )?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Apply an impulse at a contact point to both constrained particles.
    fn apply_pair_impulse(
        particles: &mut FPBDRigidParticles,
        a: usize,
        b: usize,
        impulse: FVector,
        point: FVector,
    ) -> Result<(), String> {
        if let Some(particle) = particles.get_mut(a) {
            particle
                .apply_impulse_at(impulse.map(|value| -value), point)
                .map_err(|error| format!("Collision impulse on particle {a}: {error}"))?;
        }
        if let Some(particle) = particles.get_mut(b) {
            particle
                .apply_impulse_at(impulse, point)
                .map_err(|error| format!("Collision impulse on particle {b}: {error}"))?;
        }
        Ok(())
    }
}
