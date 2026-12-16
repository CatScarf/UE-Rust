#[path = "../../Private/GeometryCollection/Facades/CollectionHierarchyFacade.rs"]
pub mod collection_hierarchy_facade;
#[path = "../../Private/GeometryCollection/Facades/CollectionTransformFacade.rs"]
pub mod collection_transform_facade;
#[path = "../../Private/Chaos/Levelset.rs"]
pub mod levelset;
#[path = "../../Private/Chaos/Collision/PBDCollisionSolver.rs"]
pub mod pbd_collision_solver;
#[path = "../../Private/Chaos/PBDRigidsEvolutionGBF.rs"]
pub mod pbd_rigids_evolution_gbf;
#[path = "../../Private/Chaos/Evolution/SolverBody.rs"]
pub mod solver_body;
#[path = "../../Private/Chaos/UniformGrid.rs"]
pub mod uniform_grid;
use ue_core::transform::{FQuat, FVector};

use crate::collision_one_shot_manifolds::collide;
use crate::island_manager::FPBDIslandManager;
use crate::particle_handle::FPBDRigidParticles;
use crate::{FAABBTree, FCollisionShape, FContactPoint, FContactPointManifold};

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

/// Subtract two vectors component-wise.
fn subtract(left: FVector, right: FVector) -> FVector {
    std::array::from_fn(|axis| left[axis] - right[axis])
}

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Multiply a 3x3 matrix by a vector.
fn matrix_vector(matrix: [[f64; 3]; 3], vector: FVector) -> FVector {
    std::array::from_fn(|row| {
        matrix[row][0] * vector[0] + matrix[row][1] * vector[1] + matrix[row][2] * vector[2]
    })
}

/// Compute the effective angular mass term for one contact offset.
fn angular_mass_term(inverse_inertia: [[f64; 3]; 3], offset: FVector, direction: FVector) -> f64 {
    let arm = cross(offset, direction);
    dot(arm, matrix_vector(inverse_inertia, arm))
}

/// Collision manifold resolved by the evolution contact solver.
#[derive(Clone, Debug)]
struct FCollisionConstraint {
    a: usize,
    b: usize,
    normal: FVector,
    points: Vec<FContactPoint>,
    normal_impulses: Vec<f64>,
}

impl FCollisionConstraint {
    /// Build a solver constraint from a collision manifold.
    fn new(a: usize, b: usize, manifold: FContactPointManifold) -> Self {
        let count = manifold.points.len();
        Self {
            a,
            b,
            normal: manifold.normal,
            points: manifold.points,
            normal_impulses: vec![0.; count],
        }
    }
}

/// Rigid body evolution with gravity, collisions, contact impulses and sleep islands.
#[derive(Clone, Debug)]
pub struct FPBDRigidsEvolution {
    particles: FPBDRigidParticles,
    gravity: FVector,
    friction: f64,
    restitution: f64,
    solver_iterations: usize,
    position_correction: f64,
    sleep: FPBDIslandManager,
}

impl FPBDRigidsEvolution {
    /// Construct an evolution with no particles and validated solver settings.
    pub fn new(gravity: FVector, friction: f64, restitution: f64) -> Result<Self, String> {
        if !gravity.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid evolution gravity {gravity:?}"));
        }
        if !friction.is_finite() || friction < 0. {
            return Err(format!("Invalid evolution friction {friction}"));
        }
        if !restitution.is_finite() || !(0. ..=1.).contains(&restitution) {
            return Err(format!("Invalid evolution restitution {restitution}"));
        }
        let sleep = FPBDIslandManager::new(0.05, 0.05, 0.5)
            .map_err(|error| format!("Failed to create sleep island manager: {error}"))?;
        Ok(Self {
            particles: FPBDRigidParticles::new(),
            gravity,
            friction,
            restitution,
            solver_iterations: 12,
            position_correction: 0.8,
            sleep,
        })
    }

    /// Borrow the particle array.
    pub fn particles(&self) -> &FPBDRigidParticles {
        &self.particles
    }

    /// Mutably borrow the particle array.
    pub fn particles_mut(&mut self) -> &mut FPBDRigidParticles {
        &mut self.particles
    }

    /// Return the gravity vector applied to dynamic particles.
    pub fn gravity(&self) -> FVector {
        self.gravity
    }

    /// Replace the gravity vector used by subsequent steps.
    pub fn set_gravity(&mut self, gravity: FVector) -> Result<(), String> {
        if !gravity.iter().all(|value| value.is_finite()) {
            return Err(format!("Invalid evolution gravity {gravity:?}"));
        }
        self.gravity = gravity;
        Ok(())
    }

    /// Return the Coulomb friction coefficient.
    pub fn friction(&self) -> f64 {
        self.friction
    }

    /// Return the restitution coefficient.
    pub fn restitution(&self) -> f64 {
        self.restitution
    }

    /// Return the number of sequential velocity solver iterations.
    pub fn solver_iterations(&self) -> usize {
        self.solver_iterations
    }

    /// Replace the sequential velocity solver iteration count.
    pub fn set_solver_iterations(&mut self, iterations: usize) -> Result<(), String> {
        if iterations == 0 {
            return Err("Solver iterations must be positive".into());
        }
        self.solver_iterations = iterations;
        Ok(())
    }

    /// Replace the fractional position correction applied to deep contacts.
    pub fn set_position_correction(&mut self, factor: f64) -> Result<(), String> {
        if !factor.is_finite() || !(0. ..=1.).contains(&factor) {
            return Err(format!("Invalid position correction factor {factor}"));
        }
        self.position_correction = factor;
        Ok(())
    }

    /// Borrow the sleep island manager.
    pub fn sleep_manager(&self) -> &FPBDIslandManager {
        &self.sleep
    }

    /// Mutably borrow the sleep island manager.
    pub fn sleep_manager_mut(&mut self) -> &mut FPBDIslandManager {
        &mut self.sleep
    }

    /// Append a dynamic particle and return its index.
    pub fn add_dynamic(
        &mut self,
        shape: FCollisionShape,
        mass: f64,
        position: FVector,
        rotation: FQuat,
    ) -> Result<usize, String> {
        self.particles.add_dynamic(shape, mass, position, rotation)
    }

    /// Append a static particle and return its index.
    pub fn add_static(
        &mut self,
        shape: FCollisionShape,
        position: FVector,
        rotation: FQuat,
    ) -> Result<usize, String> {
        self.particles.add_static(shape, position, rotation)
    }

    /// Advance velocities, solve contacts, update sleep state and integrate transforms.
    pub fn step(&mut self, dt: f64) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid evolution time step {dt}"));
        }
        self.particles
            .integrate_velocities(self.gravity, dt)
            .map_err(|error| format!("Failed to integrate velocities: {error}"))?;
        let mut contacts = self.detect_contacts()?;
        self.solve_velocities(&mut contacts)?;
        self.correct_positions(&contacts)?;
        let pairs: Vec<(usize, usize)> = contacts
            .iter()
            .map(|contact| (contact.a, contact.b))
            .collect();
        self.sleep
            .rebuild(&self.particles, &pairs)
            .map_err(|error| format!("Failed to rebuild sleep islands: {error}"))?;
        self.sleep
            .update(&mut self.particles, dt)
            .map_err(|error| format!("Failed to update sleep islands: {error}"))?;
        self.particles
            .integrate_positions(dt)
            .map_err(|error| format!("Failed to integrate positions: {error}"))?;
        Ok(())
    }

    /// Detect active shape pairs with the broadphase tree and build manifolds.
    fn detect_contacts(&self) -> Result<Vec<FCollisionConstraint>, String> {
        let bounds: Vec<(usize, crate::FAABB3)> = self
            .particles
            .iter()
            .enumerate()
            .map(|(index, particle)| (index, particle.bounds))
            .collect();
        let tree = FAABBTree::build(bounds)
            .map_err(|error| format!("Failed to build broadphase tree: {error}"))?;
        let mut candidates = Vec::new();
        for (index, particle) in self.particles.iter().enumerate() {
            tree.overlap(&particle.bounds, |payload, _| {
                if payload > index {
                    candidates.push((index, payload));
                }
                true
            });
        }
        candidates.sort_unstable();
        candidates.dedup();
        let mut contacts = Vec::new();
        for (left, right) in candidates {
            let first = self
                .particles
                .get(left)
                .ok_or_else(|| format!("Broadphase pair references missing particle {left}"))?;
            let second = self
                .particles
                .get(right)
                .ok_or_else(|| format!("Broadphase pair references missing particle {right}"))?;
            let active = (first.is_dynamic() && !first.sleeping)
                || (second.is_dynamic() && !second.sleeping);
            if !active {
                continue;
            }
            let manifold = collide(
                &first.shape,
                &first.transform(),
                &second.shape,
                &second.transform(),
            )
            .map_err(|error| {
                format!("Collision detection failed for particles ({left}, {right}): {error}")
            })?;
            if let Some(manifold) = manifold
                && !manifold.points.is_empty()
            {
                contacts.push(FCollisionConstraint::new(left, right, manifold));
            }
        }
        Ok(contacts)
    }

    /// Apply a symmetric impulse pair to two particles at a world point.
    fn apply_pair_impulse(
        &mut self,
        a: usize,
        b: usize,
        impulse_on_b: FVector,
        point: FVector,
    ) -> Result<(), String> {
        let impulse_on_a = impulse_on_b.map(|value| -value);
        if let Some(particle) = self.particles.get_mut(a) {
            particle
                .apply_impulse_at(impulse_on_a, point)
                .map_err(|error| format!("Failed to impulse particle {a}: {error}"))?;
        }
        if let Some(particle) = self.particles.get_mut(b) {
            particle
                .apply_impulse_at(impulse_on_b, point)
                .map_err(|error| format!("Failed to impulse particle {b}: {error}"))?;
        }
        Ok(())
    }

    /// Solve all contact velocities for the configured number of iterations.
    fn solve_velocities(&mut self, contacts: &mut [FCollisionConstraint]) -> Result<(), String> {
        if contacts.is_empty() {
            return Ok(());
        }
        for _ in 0..self.solver_iterations {
            for constraint in contacts.iter_mut() {
                for point_index in 0..constraint.points.len() {
                    let point = constraint.points[point_index];
                    self.solve_contact_point(constraint, point_index, point)?;
                }
            }
        }
        Ok(())
    }

    /// Resolve one contact point with normal and Coulomb friction impulses.
    fn solve_contact_point(
        &mut self,
        constraint: &mut FCollisionConstraint,
        point_index: usize,
        point: FContactPoint,
    ) -> Result<(), String> {
        let a_index = constraint.a;
        let b_index = constraint.b;
        let normal = constraint.normal;
        let Some(first) = self.particles.get(a_index) else {
            return Ok(());
        };
        let Some(second) = self.particles.get(b_index) else {
            return Ok(());
        };
        let inverse_mass_a = first.inverse_mass;
        let inverse_mass_b = second.inverse_mass;
        if inverse_mass_a <= 0. && inverse_mass_b <= 0. {
            return Ok(());
        }
        let inverse_inertia_a = first.world_inverse_inertia();
        let inverse_inertia_b = second.world_inverse_inertia();
        let offset_a = subtract(point.location, first.position);
        let offset_b = subtract(point.location, second.position);
        let relative_initial = subtract(
            second.velocity_at(point.location),
            first.velocity_at(point.location),
        );
        let normal_velocity = dot(relative_initial, normal);
        let angular_a = angular_mass_term(inverse_inertia_a, offset_a, normal);
        let angular_b = angular_mass_term(inverse_inertia_b, offset_b, normal);
        let denominator = inverse_mass_a + inverse_mass_b + angular_a + angular_b;
        if !denominator.is_finite() || denominator <= 1e-12 {
            return Ok(());
        }
        let restitution = if normal_velocity < -1. {
            self.restitution
        } else {
            0.
        };
        let impulse = -(1. + restitution) * normal_velocity / denominator;
        let previous = constraint.normal_impulses[point_index];
        let accumulated = (previous + impulse).max(0.);
        let delta = accumulated - previous;
        if delta.abs() > 0. {
            let impulse_on_b = normal.map(|value| value * delta);
            self.apply_pair_impulse(a_index, b_index, impulse_on_b, point.location)?;
            constraint.normal_impulses[point_index] = accumulated;
        }
        if self.friction > 0. && accumulated > 0. {
            self.solve_contact_friction(
                constraint,
                point,
                inverse_mass_a,
                inverse_mass_b,
                accumulated,
            )?;
        }
        Ok(())
    }

    /// Apply a clamped tangential friction impulse at one contact point.
    fn solve_contact_friction(
        &mut self,
        constraint: &FCollisionConstraint,
        point: FContactPoint,
        inverse_mass_a: f64,
        inverse_mass_b: f64,
        normal_impulse: f64,
    ) -> Result<(), String> {
        let normal = constraint.normal;
        let Some(first) = self.particles.get(constraint.a) else {
            return Ok(());
        };
        let Some(second) = self.particles.get(constraint.b) else {
            return Ok(());
        };
        let inverse_inertia_a = first.world_inverse_inertia();
        let inverse_inertia_b = second.world_inverse_inertia();
        let relative = subtract(
            second.velocity_at(point.location),
            first.velocity_at(point.location),
        );
        let normal_velocity = dot(relative, normal);
        let tangent: FVector =
            std::array::from_fn(|axis| relative[axis] - normal[axis] * normal_velocity);
        let tangent_speed = magnitude(tangent);
        if !tangent_speed.is_finite() || tangent_speed <= 1e-8 {
            return Ok(());
        }
        let tangent_direction = tangent.map(|value| value / tangent_speed);
        let offset_a = subtract(point.location, first.position);
        let offset_b = subtract(point.location, second.position);
        let angular_a = angular_mass_term(inverse_inertia_a, offset_a, tangent_direction);
        let angular_b = angular_mass_term(inverse_inertia_b, offset_b, tangent_direction);
        let denominator = inverse_mass_a + inverse_mass_b + angular_a + angular_b;
        if !denominator.is_finite() || denominator <= 1e-12 {
            return Ok(());
        }
        let raw = -tangent_speed / denominator;
        let maximum = self.friction * normal_impulse;
        let tangent_impulse = raw.clamp(-maximum, maximum);
        if tangent_impulse.abs() > 0. {
            let impulse_on_b = tangent_direction.map(|value| value * tangent_impulse);
            self.apply_pair_impulse(constraint.a, constraint.b, impulse_on_b, point.location)?;
        }
        Ok(())
    }

    /// Push overlapping particles apart to remove the deepest manifold penetration.
    fn correct_positions(&mut self, contacts: &[FCollisionConstraint]) -> Result<(), String> {
        for constraint in contacts {
            let Some(first) = self.particles.get(constraint.a) else {
                continue;
            };
            let Some(second) = self.particles.get(constraint.b) else {
                continue;
            };
            let inverse_mass_a = first.inverse_mass;
            let inverse_mass_b = second.inverse_mass;
            let total_inverse_mass = inverse_mass_a + inverse_mass_b;
            if !total_inverse_mass.is_finite() || total_inverse_mass <= 0. {
                continue;
            }
            let Some(deepest) = constraint
                .points
                .iter()
                .min_by(|left, right| left.separation.total_cmp(&right.separation))
            else {
                continue;
            };
            let penetration = -deepest.separation;
            if !penetration.is_finite() || penetration <= 0. {
                continue;
            }
            let correction = penetration * self.position_correction;
            let move_a = correction * inverse_mass_a / total_inverse_mass;
            let move_b = correction * inverse_mass_b / total_inverse_mass;
            let normal = constraint.normal;
            if inverse_mass_a > 0.
                && let Some(particle) = self.particles.get_mut(constraint.a)
            {
                for axis in 0..3 {
                    particle.position[axis] -= normal[axis] * move_a;
                }
                particle.wake();
            }
            if inverse_mass_b > 0.
                && let Some(particle) = self.particles.get_mut(constraint.b)
            {
                for axis in 0..3 {
                    particle.position[axis] += normal[axis] * move_b;
                }
                particle.wake();
            }
        }
        Ok(())
    }
}
