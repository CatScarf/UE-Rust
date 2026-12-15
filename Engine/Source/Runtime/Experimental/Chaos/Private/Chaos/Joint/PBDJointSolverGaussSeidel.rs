use ue_core::transform::{FTransform, FVector};

use crate::particle_handle::FPBDRigidParticles;
use crate::pbd_joint_constraint_utilities as joint_utils;
use crate::pbd_joint_constraints::{
    EJointMotionType, FPBDJointConstraint, FPBDJointConstraints, FPBDJointSettings,
};

/// Compute the linear positional correction in connector-zero local space.
fn linear_correction(settings: &FPBDJointSettings, local_delta: FVector, dt: f64) -> FVector {
    let mut correction = [0.; 3];
    for axis in 0..3 {
        let motion = settings.linear_motion_types[axis];
        match motion {
            EJointMotionType::Locked => correction[axis] += -local_delta[axis],
            EJointMotionType::Limited => {
                let limit = settings.linear_limit.max(0.);
                if local_delta[axis] > limit {
                    correction[axis] += limit - local_delta[axis];
                } else if local_delta[axis] < -limit {
                    correction[axis] += -limit - local_delta[axis];
                }
            }
            EJointMotionType::Free => {}
        }
        if motion == EJointMotionType::Locked {
            continue;
        }
        if settings.linear_position_drive_enabled[axis] {
            let target = settings.linear_drive_position_target[axis]
                + settings.linear_drive_velocity_target[axis] * dt;
            let stiffness = settings.linear_drive_stiffness[axis].clamp(0., 1.);
            correction[axis] += (target - local_delta[axis]) * stiffness;
        } else if settings.linear_velocity_drive_enabled[axis] {
            let target = settings.linear_drive_velocity_target[axis] * dt;
            let stiffness = settings.linear_drive_damping[axis].clamp(0., 1.);
            correction[axis] += (target - local_delta[axis]) * stiffness;
        }
    }
    correction
}

/// Compute the angular target decomposition for the joint drive target.
fn angular_target_angles(settings: &FPBDJointSettings) -> (f64, f64, f64) {
    let target = settings.angular_drive_position_target;
    let (swing2, swing1) = joint_utils::swing_angles(target);
    (joint_utils::twist_angle(target), swing2, swing1)
}

/// Compute one angular axis correction for a limit, lock or drive row.
fn angular_axis_correction(
    settings: &FPBDJointSettings,
    index: usize,
    angle: f64,
    target_angle: f64,
) -> f64 {
    let motion = settings.angular_motion_types[index];
    let limit = settings.angular_limits[index].max(0.);
    let mut correction = 0.;
    match motion {
        EJointMotionType::Locked => correction += -angle,
        EJointMotionType::Limited => {
            if angle > limit {
                correction += limit - angle;
            } else if angle < -limit {
                correction += -limit - angle;
            }
        }
        EJointMotionType::Free => {}
    }
    if motion != EJointMotionType::Locked {
        let slerp_enabled = settings.angular_slerp_position_drive_enabled
            || settings.angular_slerp_velocity_drive_enabled;
        let axis_enabled = if index == 0 {
            settings.angular_twist_position_drive_enabled
                || settings.angular_twist_velocity_drive_enabled
        } else {
            settings.angular_swing_position_drive_enabled
                || settings.angular_swing_velocity_drive_enabled
        };
        if slerp_enabled || axis_enabled {
            let stiffness = settings.angular_drive_stiffness[index].clamp(0., 1.);
            correction += (target_angle - angle) * stiffness;
        }
    }
    correction
}

/// Check that two particle indices are present before solving a joint.
fn validate_particle_indices(
    particles: &FPBDRigidParticles,
    constraint: &FPBDJointConstraint,
) -> Result<(), String> {
    if particles.get(constraint.particle0).is_none() {
        return Err(format!(
            "Joint particle index {} is missing",
            constraint.particle0
        ));
    }
    if particles.get(constraint.particle1).is_none() {
        return Err(format!(
            "Joint particle index {} is missing",
            constraint.particle1
        ));
    }
    Ok(())
}

/// Per-joint body data gathered once for both linear and angular corrections.
struct FJointBodyData {
    settings: FPBDJointSettings,
    transform0: FTransform,
    transform1: FTransform,
    inverse_mass0: f64,
    inverse_mass1: f64,
    inverse_inertia0: [[f64; 3]; 3],
    inverse_inertia1: [[f64; 3]; 3],
}
/// Gauss-Seidel joint solver operating on positional and angular errors.
#[derive(Clone, Debug)]
pub struct FPBDJointSolver {
    iterations: usize,
}

impl Default for FPBDJointSolver {
    /// Construct a solver with the default number of iterations.
    fn default() -> Self {
        Self { iterations: 8 }
    }
}

impl FPBDJointSolver {
    /// Construct a solver with an explicit positive iteration count.
    pub fn new(iterations: usize) -> Result<Self, String> {
        if iterations == 0 {
            return Err("Joint solver iterations must be positive".into());
        }
        Ok(Self { iterations })
    }

    /// Return the configured iteration count.
    pub fn iterations(&self) -> usize {
        self.iterations
    }

    /// Solve every enabled joint constraint for the requested iterations.
    pub fn apply_constraints(
        &mut self,
        particles: &mut FPBDRigidParticles,
        constraints: &mut FPBDJointConstraints,
        dt: f64,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid joint solver time step {dt}"));
        }
        for iteration in 0..self.iterations {
            for constraint in constraints.constraints_mut() {
                self.solve_constraint(particles, constraint, dt, iteration)?;
            }
        }
        particles
            .update_bounds()
            .map_err(|error| format!("Failed to update bounds after joint solve: {error}"))?;
        Ok(())
    }

    /// Apply one Gauss-Seidel pass to a single joint constraint.
    fn solve_constraint(
        &mut self,
        particles: &mut FPBDRigidParticles,
        constraint: &mut FPBDJointConstraint,
        dt: f64,
        iteration: usize,
    ) -> Result<(), String> {
        if constraint.state.disabled || constraint.state.broken {
            return Ok(());
        }
        validate_particle_indices(particles, constraint)?;
        let bodies = {
            let particle0 = particles
                .get(constraint.particle0)
                .ok_or_else(|| format!("Missing joint particle {}", constraint.particle0))?;
            let particle1 = particles
                .get(constraint.particle1)
                .ok_or_else(|| format!("Missing joint particle {}", constraint.particle1))?;
            let settings = constraint.settings.clone();
            let parent_scale = settings.parent_inv_mass_scale.max(0.);
            let (transform0, transform1) =
                joint_utils::connector_transforms(particle0, particle1, &settings);
            FJointBodyData {
                settings,
                transform0,
                transform1,
                inverse_mass0: particle0.inverse_mass,
                inverse_mass1: particle1.inverse_mass * parent_scale,
                inverse_inertia0: particle0.world_inverse_inertia(),
                inverse_inertia1: particle1
                    .world_inverse_inertia()
                    .map(|row| row.map(|value| value * parent_scale)),
            }
        };
        if bodies.inverse_mass0 + bodies.inverse_mass1 <= 1e-12 {
            return Ok(());
        }
        self.solve_linear(particles, constraint, &bodies, dt)?;
        self.solve_angular(particles, constraint, &bodies)?;
        if iteration + 1 == self.iterations {
            self.check_break(particles, constraint, dt)?;
        }
        Ok(())
    }

    /// Apply the linear positional correction of one joint.
    fn solve_linear(
        &mut self,
        particles: &mut FPBDRigidParticles,
        constraint: &mut FPBDJointConstraint,
        bodies: &FJointBodyData,
        dt: f64,
    ) -> Result<(), String> {
        let settings = &bodies.settings;
        let delta_world =
            joint_utils::subtract(bodies.transform1.translation, bodies.transform0.translation);
        let local_delta = bodies.transform0.rotation.inverse().rotate(delta_world);
        let correction_local = linear_correction(settings, local_delta, dt);
        let correction_world = bodies.transform0.rotation.rotate(correction_local);
        let factor = settings.stiffness.clamp(0., 1.) * settings.linear_projection.clamp(0., 1.);
        let total_inverse_mass = bodies.inverse_mass0 + bodies.inverse_mass1;
        if factor <= 0. || total_inverse_mass <= 1e-12 {
            return Ok(());
        }
        let move0 = correction_world
            .map(|value| value * factor * bodies.inverse_mass0 / total_inverse_mass);
        let move1 = correction_world
            .map(|value| value * factor * bodies.inverse_mass1 / total_inverse_mass);
        if bodies.inverse_mass0 > 0.
            && let Some(particle) = particles.get_mut(constraint.particle0)
        {
            for axis in 0..3 {
                particle.position[axis] -= move0[axis];
            }
            particle.wake();
        }
        if bodies.inverse_mass1 > 0.
            && let Some(particle) = particles.get_mut(constraint.particle1)
        {
            for axis in 0..3 {
                particle.position[axis] += move1[axis];
            }
            particle.wake();
        }
        let impulse_scale = factor / total_inverse_mass;
        for axis in 0..3 {
            constraint.state.linear_impulse[axis] += correction_world[axis] * impulse_scale;
        }
        Ok(())
    }

    /// Apply the angular limit, lock and drive corrections of one joint.
    fn solve_angular(
        &mut self,
        particles: &mut FPBDRigidParticles,
        constraint: &mut FPBDJointConstraint,
        bodies: &FJointBodyData,
    ) -> Result<(), String> {
        let settings = &bodies.settings;
        let relative = bodies
            .transform0
            .rotation
            .inverse()
            .compose(bodies.transform1.rotation);
        let (target_twist, target_swing2, target_swing1) = angular_target_angles(settings);
        let (swing2, swing1) = joint_utils::swing_angles(relative);
        let angles = [joint_utils::twist_angle(relative), swing2, swing1];
        let targets = [target_twist, target_swing2, target_swing1];
        let local_axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        let projection =
            settings.stiffness.clamp(0., 1.) * settings.angular_projection.clamp(0., 1.);
        for index in 0..3 {
            let correction =
                angular_axis_correction(settings, index, angles[index], targets[index])
                    * projection;
            if correction.abs() <= 1e-12 {
                continue;
            }
            let world_axis = bodies.transform0.rotation.rotate(local_axes[index]);
            let inverse_inertia0_axis =
                joint_utils::inverse_inertia_along(bodies.inverse_inertia0, world_axis);
            let inverse_inertia1_axis =
                joint_utils::inverse_inertia_along(bodies.inverse_inertia1, world_axis);
            let total_inverse_inertia = inverse_inertia0_axis + inverse_inertia1_axis;
            if total_inverse_inertia <= 1e-12 {
                continue;
            }
            let angle0 = correction * inverse_inertia0_axis / total_inverse_inertia;
            let angle1 = correction * inverse_inertia1_axis / total_inverse_inertia;
            if let Some(particle) = particles.get_mut(constraint.particle0) {
                joint_utils::rotate_particle_world(particle, world_axis, -angle0)?;
                particle.wake();
            }
            if let Some(particle) = particles.get_mut(constraint.particle1) {
                joint_utils::rotate_particle_world(particle, world_axis, angle1)?;
                particle.wake();
            }
            let impulse_scale = projection / total_inverse_inertia;
            for axis in 0..3 {
                constraint.state.angular_impulse[axis] +=
                    world_axis[axis] * correction * impulse_scale;
            }
        }
        Ok(())
    }
    /// Update break and violation state from accumulated solver impulses.
    fn check_break(
        &mut self,
        _particles: &mut FPBDRigidParticles,
        constraint: &mut FPBDJointConstraint,
        dt: f64,
    ) -> Result<(), String> {
        let settings = &constraint.settings;
        let linear_violation = joint_utils::magnitude(constraint.state.linear_impulse) / dt;
        let angular_violation = joint_utils::magnitude(constraint.state.angular_impulse) / dt;
        constraint.state.linear_violation = linear_violation as f32;
        constraint.state.angular_violation = angular_violation as f32;
        constraint.state.violating = (settings.linear_violation_callback_threshold > 0.
            && linear_violation > settings.linear_violation_callback_threshold)
            || (settings.angular_violation_callback_threshold > 0.
                && angular_violation > settings.angular_violation_callback_threshold);
        let linear_break =
            settings.linear_break_force > 0. && linear_violation > settings.linear_break_force;
        let angular_break =
            settings.angular_break_torque > 0. && angular_violation > settings.angular_break_torque;
        if linear_break || angular_break {
            constraint.state.broken = true;
            constraint.state.breaking = true;
        }
        Ok(())
    }
}

/// Solve all joints with a default solver instance.
pub fn solve_joint_constraints(
    particles: &mut FPBDRigidParticles,
    constraints: &mut FPBDJointConstraints,
    dt: f64,
) -> Result<(), String> {
    let mut solver = FPBDJointSolver::default();
    solver.apply_constraints(particles, constraints, dt)
}
