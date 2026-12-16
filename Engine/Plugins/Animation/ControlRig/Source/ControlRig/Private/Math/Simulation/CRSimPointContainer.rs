use crate::cr_sim_container::FCRSimContainer;
use crate::cr_sim_linear_spring::FCRSimLinearSpring;
use crate::cr_sim_point_constraint::FCRSimPointConstraint;
use crate::cr_sim_point_force::FCRSimPointForce;
use crate::cr_sim_soft_collision::FCRSimSoftCollision;
use rig_vm::rig_vm_math_library as math_lib;
use rig_vm::rig_vm_math_library::FRigVMSimPoint;

/// Particle simulation container matching UE 6 FCRSimPointContainer.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FCRSimPointContainer {
    pub container: FCRSimContainer,
    pub points: Vec<FRigVMSimPoint>,
    pub springs: Vec<FCRSimLinearSpring>,
    pub forces: Vec<FCRSimPointForce>,
    pub collision_volumes: Vec<FCRSimSoftCollision>,
    pub constraints: Vec<FCRSimPointConstraint>,
    pub previous_step: Vec<FRigVMSimPoint>,
}

impl FCRSimPointContainer {
    /// Reset simulation timers and clear points, springs, constraints, and previous step cache.
    pub fn reset(&mut self) {
        self.container.reset();
        self.points.clear();
        self.springs.clear();
        self.constraints.clear();
        self.previous_step.clear();
    }

    /// Reset timers and zero all point velocities while retaining topology.
    pub fn reset_time(&mut self) {
        self.container.reset_time();
        self.previous_step.clear();
        for p in &mut self.points {
            p.linear_velocity = [0.0; 3];
        }
    }

    /// Return the temporally interpolated point between PreviousStep and current Points.
    pub fn get_point_interpolated(&self, index: usize) -> Option<FRigVMSimPoint> {
        let mut point = *self.points.get(index)?;
        if self.container.time_left_for_step <= 1.0e-8
            || self.previous_step.len() != self.points.len()
        {
            return Some(point);
        }
        let t = 1.0 - self.container.time_left_for_step / self.container.time_step;
        let td = f64::from(t);
        let prev = self.previous_step[index];
        point.position = math_lib::vec3_lerp(prev.position, point.position, td);
        point.size = prev.size + (point.size - prev.size) * t;
        point.linear_velocity =
            math_lib::vec3_lerp(prev.linear_velocity, point.linear_velocity, td);
        Some(point)
    }

    /// Advance the point simulation with fixed-step Verlet integration.
    pub fn step_verlet(&mut self, delta_time: f32, blend: f32) {
        self.container.time_left_for_step -= delta_time;
        if self.container.time_left_for_step >= 0.0 || self.container.time_step <= 1.0e-6 {
            return;
        }
        while self.container.time_left_for_step < 0.0 {
            self.container.time_left_for_step += self.container.time_step;
            self.container.accumulated_time += self.container.time_step;
            self.cache_previous_step();
            self.integrate_springs();
            self.integrate_forces_and_volumes();
            let dt = self.container.time_step;
            for (point, prev) in self.points.iter_mut().zip(self.previous_step.iter()) {
                *point = prev.integrate_verlet(point.linear_velocity, blend, dt);
            }
            self.apply_constraints();
        }
    }

    /// Advance the point simulation with fixed-step semi-explicit Euler integration.
    pub fn step_semi_explicit_euler(&mut self, delta_time: f32) {
        self.container.time_left_for_step -= delta_time;
        if self.container.time_left_for_step >= 0.0 || self.container.time_step <= 1.0e-6 {
            return;
        }
        while self.container.time_left_for_step < 0.0 {
            self.container.time_left_for_step += self.container.time_step;
            self.container.accumulated_time += self.container.time_step;
            self.cache_previous_step();
            self.integrate_springs();
            self.integrate_forces_and_volumes();
            let dt = self.container.time_step;
            for (point, prev) in self.points.iter_mut().zip(self.previous_step.iter()) {
                *point = prev.integrate_semi_explicit_euler(point.linear_velocity, dt);
            }
            self.apply_constraints();
        }
    }

    /// Snapshot current points into PreviousStep and clear force accumulators in LinearVelocity.
    fn cache_previous_step(&mut self) {
        self.previous_step = self.points.clone();
        for p in &mut self.points {
            p.linear_velocity = [0.0; 3];
        }
    }

    /// Accumulate linear spring forces into each point's force buffer.
    fn integrate_springs(&mut self) {
        for spring in &self.springs {
            if spring.subject_a < 0 || spring.subject_b < 0 {
                continue;
            }
            let ia = spring.subject_a as usize;
            let ib = spring.subject_b as usize;
            if ia >= self.previous_step.len() || ib >= self.previous_step.len() {
                continue;
            }
            let (fa, fb) =
                spring.calculate_for_points(&self.previous_step[ia], &self.previous_step[ib]);
            self.points[ia].linear_velocity =
                math_lib::vec3_add(self.points[ia].linear_velocity, fa);
            self.points[ib].linear_velocity =
                math_lib::vec3_add(self.points[ib].linear_velocity, fb);
        }
    }

    /// Accumulate external forces and soft collision repulsion into each point.
    fn integrate_forces_and_volumes(&mut self) {
        let dt = self.container.time_step;
        for (point, prev) in self.points.iter_mut().zip(self.previous_step.iter()) {
            for force in &self.forces {
                point.linear_velocity =
                    math_lib::vec3_add(point.linear_velocity, force.calculate(prev, dt));
            }
            for volume in &self.collision_volumes {
                point.linear_velocity =
                    math_lib::vec3_add(point.linear_velocity, volume.calculate_for_point(prev, dt));
            }
        }
    }

    /// Apply positional distance and plane constraints in sequence.
    fn apply_constraints(&mut self) {
        let n = self.points.len();
        for constraint in &self.constraints {
            if constraint.subject_a < 0 || (constraint.subject_a as usize) >= n {
                continue;
            }
            let ia = constraint.subject_a as usize;
            let ib = if constraint.subject_b < 0 || (constraint.subject_b as usize) >= n {
                ia
            } else {
                constraint.subject_b as usize
            };
            if ia == ib {
                let mut dummy = self.points[ia];
                constraint.apply(&mut self.points[ia], &mut dummy);
            } else if ia < ib {
                let (left, right) = self.points.split_at_mut(ib);
                constraint.apply(&mut left[ia], &mut right[0]);
            } else {
                let (left, right) = self.points.split_at_mut(ia);
                constraint.apply(&mut right[0], &mut left[ib]);
            }
        }
    }
}
