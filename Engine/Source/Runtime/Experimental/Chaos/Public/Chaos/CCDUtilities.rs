use ue_core::transform::{FQuat, FTransform, FVector};

use crate::particle_handle::{FPBDRigidParticle, FPBDRigidParticles};

/// Dot product of two vectors.
fn dot(left: FVector, right: FVector) -> f64 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// Compute a vector magnitude.
fn magnitude(value: FVector) -> f64 {
    value[0].hypot(value[1]).hypot(value[2])
}

/// Build a unit quaternion from an axis and angle.
fn quaternion_from_axis_angle(axis: FVector, angle: f64) -> FQuat {
    let length = magnitude(axis);
    if !length.is_finite() || length <= f64::EPSILON || angle == 0. {
        return FQuat([0., 0., 0., 1.]);
    }
    let half = angle * 0.5;
    let scale = half.sin() / length;
    FQuat([
        axis[0] * scale,
        axis[1] * scale,
        axis[2] * scale,
        half.cos(),
    ])
}

/// Dynamic particle data used while applying CCD constraints.
#[derive(Clone, Debug)]
pub struct FCCDParticle {
    pub particle: usize,
    pub overlapping_dynamic_particles: Vec<usize>,
    pub attached_constraints: Vec<usize>,
    pub island: i32,
    pub toi: f64,
    pub done: bool,
}

impl Default for FCCDParticle {
    /// Construct an empty CCD particle record.
    fn default() -> Self {
        Self {
            particle: 0,
            overlapping_dynamic_particles: Vec::new(),
            attached_constraints: Vec::new(),
            island: -1,
            toi: 1.,
            done: false,
        }
    }
}

impl FCCDParticle {
    /// Construct a CCD particle record for one rigid particle index.
    pub fn new(particle: usize) -> Self {
        Self {
            particle,
            ..Self::default()
        }
    }

    /// Record one overlapping dynamic CCD particle.
    pub fn add_overlapping_dynamic_particle(&mut self, other: usize) {
        if other != self.particle && !self.overlapping_dynamic_particles.contains(&other) {
            self.overlapping_dynamic_particles.push(other);
        }
    }

    /// Record one CCD constraint attached to this particle.
    pub fn add_constraint(&mut self, constraint: usize) {
        if !self.attached_constraints.contains(&constraint) {
            self.attached_constraints.push(constraint);
        }
    }
}

/// One swept CCD constraint connecting two rigid particles.
#[derive(Clone, Debug)]
pub struct FCCDConstraint {
    pub particle: [usize; 2],
    pub island: i32,
    pub processed_count: i32,
    pub fast_moving_kinematic_index: i32,
    pub net_impulse: FVector,
    pub toi: f64,
    pub normal: FVector,
}

impl FCCDConstraint {
    /// Construct a swept constraint with a normalized time of impact and normal.
    pub fn new(
        particle0: usize,
        particle1: usize,
        toi: f64,
        normal: FVector,
    ) -> Result<Self, String> {
        if !toi.is_finite() || !(0. ..=1.).contains(&toi) {
            return Err(format!("Invalid CCD time of impact {toi}"));
        }
        let length = magnitude(normal);
        if !length.is_finite() || length <= f64::EPSILON {
            return Err(format!("Invalid CCD contact normal {normal:?}"));
        }
        Ok(Self {
            particle: [particle0, particle1],
            island: -1,
            processed_count: 0,
            fast_moving_kinematic_index: -1,
            net_impulse: [0.; 3],
            toi,
            normal: normal.map(|value| value / length),
        })
    }

    /// Return the fast moving kinematic particle slot for this constraint.
    pub fn get_fast_moving_kinematic_index(&self) -> i32 {
        self.fast_moving_kinematic_index
    }
}

/// Stateless CCD helper formulas shared by the CCD solver and tests.
pub struct FCCDHelpers;

impl FCCDHelpers {
    /// Compute a particle transform at a fraction of the current time step.
    pub fn get_particle_transform_at_toi(
        particle: &FPBDRigidParticle,
        toi: f64,
        dt: f64,
    ) -> FTransform {
        let remaining = dt * (1. - toi);
        let translation: FVector = std::array::from_fn(|axis| {
            particle.position[axis] - particle.linear_velocity[axis] * remaining
        });
        let angular_velocity = particle.angular_velocity;
        let length = magnitude(angular_velocity);
        let rotation = if length > 1e-12 {
            let delta = quaternion_from_axis_angle(
                angular_velocity.map(|value| value / length),
                -length * remaining,
            );
            delta.compose(particle.rotation)
        } else {
            particle.rotation
        };
        FTransform {
            rotation,
            translation,
            scale: particle.transform().scale,
        }
    }

    /// Test whether local-space motion exceeds the supplied per-axis threshold.
    pub fn delta_exceeds_threshold(
        axis_threshold: FVector,
        delta_x: FVector,
        rotation: FQuat,
    ) -> bool {
        let local = rotation.inverse().rotate(delta_x);
        (0..3).any(|axis| local[axis].abs() > axis_threshold[axis])
    }

    /// Compute the local delta, threshold and difference for one moving particle.
    pub fn delta_exceeds_threshold_single(
        axis_threshold: FVector,
        delta_x: FVector,
        rotation: FQuat,
    ) -> (bool, FVector, FVector, FVector) {
        let local = rotation.inverse().rotate(delta_x);
        let local_abs = local.map(f64::abs);
        let threshold = axis_threshold.map(f64::abs);
        let difference: FVector = std::array::from_fn(|axis| local_abs[axis] - threshold[axis]);
        let exceeds = difference.iter().any(|value| *value > 0.);
        (exceeds, local_abs, threshold, difference)
    }

    /// Compute closing motion thresholds for a pair of moving particles.
    pub fn delta_exceeds_threshold_pair(
        axis_threshold0: FVector,
        axis_threshold1: FVector,
        delta_x0: FVector,
        delta_x1: FVector,
        rotation0: FQuat,
        rotation1: FQuat,
    ) -> (bool, FVector, FVector, FVector) {
        let relative_world: FVector = std::array::from_fn(|axis| delta_x0[axis] - delta_x1[axis]);
        let local_delta = rotation0.inverse().rotate(relative_world).map(f64::abs);
        let local_threshold1 = rotation0
            .inverse()
            .rotate(rotation1.rotate(axis_threshold1));
        let threshold: FVector =
            std::array::from_fn(|axis| axis_threshold0[axis].abs() + local_threshold1[axis].abs());
        let difference: FVector = std::array::from_fn(|axis| local_delta[axis] - threshold[axis]);
        let exceeds = difference.iter().any(|value| *value > 0.);
        (exceeds, local_delta, threshold, difference)
    }
}

/// CCD manager applying swept impacts and projecting the final particle transforms.
#[derive(Clone, Debug, Default)]
pub struct FCCDManager;

impl FCCDManager {
    /// Construct an empty CCD manager.
    pub fn new() -> Self {
        Self
    }

    /// Move swept particles to their impact transforms and apply normal impulses.
    pub fn apply_ccd(
        &mut self,
        particles: &mut FPBDRigidParticles,
        constraints: &mut [FCCDConstraint],
        dt: f64,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid CCD time step {dt}"));
        }
        for (constraint_index, constraint) in constraints.iter_mut().enumerate() {
            let a = constraint.particle[0];
            let b = constraint.particle[1];
            if particles.get(a).is_none() || particles.get(b).is_none() {
                return Err(format!(
                    "CCD constraint {constraint_index} references a missing particle"
                ));
            }
            let remaining = 1. - constraint.toi;
            for index in [a, b] {
                if let Some(particle) = particles.get_mut(index)
                    && particle.is_dynamic()
                {
                    for axis in 0..3 {
                        particle.position[axis] -= particle.linear_velocity[axis] * dt * remaining;
                    }
                }
            }
            let midpoint: FVector = {
                let p0 = particles.get(a).ok_or("Missing CCD particle")?;
                let p1 = particles.get(b).ok_or("Missing CCD particle")?;
                std::array::from_fn(|axis| (p0.position[axis] + p1.position[axis]) * 0.5)
            };
            let (velocity_a, velocity_b, inverse_mass_a, inverse_mass_b) = {
                let p0 = particles.get(a).ok_or("Missing CCD particle")?;
                let p1 = particles.get(b).ok_or("Missing CCD particle")?;
                (
                    p0.velocity_at(midpoint),
                    p1.velocity_at(midpoint),
                    p0.inverse_mass,
                    p1.inverse_mass,
                )
            };
            let relative: FVector = std::array::from_fn(|axis| velocity_b[axis] - velocity_a[axis]);
            let normal_velocity = dot(relative, constraint.normal);
            let total_inverse_mass = inverse_mass_a + inverse_mass_b;
            if normal_velocity >= 0. || total_inverse_mass <= 1e-12 {
                continue;
            }
            let impulse = -normal_velocity / total_inverse_mass;
            let impulse_on_b = constraint.normal.map(|value| value * impulse);
            let impulse_on_a = impulse_on_b.map(|value| -value);
            if let Some(particle) = particles.get_mut(a) {
                particle
                    .apply_impulse_at(impulse_on_a, midpoint)
                    .map_err(|error| {
                        format!("Failed to apply CCD impulse to particle {a}: {error}")
                    })?;
            }
            if let Some(particle) = particles.get_mut(b) {
                particle
                    .apply_impulse_at(impulse_on_b, midpoint)
                    .map_err(|error| {
                        format!("Failed to apply CCD impulse to particle {b}: {error}")
                    })?;
            }
            constraint.processed_count += 1;
            for axis in 0..3 {
                constraint.net_impulse[axis] += impulse_on_b[axis];
            }
        }
        particles
            .update_bounds()
            .map_err(|error| format!("Failed to update CCD bounds: {error}"))?;
        Ok(())
    }

    /// Refresh particle bounds after CCD projection has been applied.
    pub fn project_ccd(
        &mut self,
        particles: &mut FPBDRigidParticles,
        constraints: &[FCCDConstraint],
    ) -> Result<(), String> {
        for constraint in constraints {
            for index in constraint.particle {
                let Some(particle) = particles.get_mut(index) else {
                    return Err(format!(
                        "CCD constraint references missing particle {index}"
                    ));
                };
                particle
                    .update_bounds()
                    .map_err(|error| format!("Failed to project CCD particle {index}: {error}"))?;
            }
        }
        Ok(())
    }
}
