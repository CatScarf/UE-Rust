//! Gravity-Based-Forces rigid-body evolution pipeline matching UE 6 `FPBDRigidsEvolutionGBF`.

use std::collections::{BTreeMap, VecDeque};
use ue_core::transform::{FQuat, FVector};

use crate::collision_one_shot_manifolds::collide;
use crate::island_manager::FPBDIslandManager;
use crate::particle_handle::{FPBDRigidParticle, FPBDRigidParticles};
use crate::pbd_rigids_evolution::pbd_collision_solver::{
    FConstraintSolverBody, FManifoldPointFlags, FManifoldPointInit, FPBDCollisionSolver,
    build_orthonormal_tangents,
};
use crate::{FAABBTree, FCollisionShape, FContactPointManifold};

const SMALL_NUMBER: f64 = 1e-8;

/// Dot product of two 3D vectors.
fn dot(a: FVector, b: FVector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Subtract two 3D vectors.
fn sub(a: FVector, b: FVector) -> FVector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Add two 3D vectors.
fn add(a: FVector, b: FVector) -> FVector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Scale a 3D vector by a scalar.
fn scale(v: FVector, s: f64) -> FVector {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// Euclidean magnitude of a 3D vector.
fn magnitude(v: FVector) -> f64 {
    dot(v, v).sqrt()
}

/// Normalize a quaternion, returning identity if degenerate.
fn normalize_quat(q: FQuat) -> FQuat {
    let len = (q.0[0] * q.0[0] + q.0[1] * q.0[1] + q.0[2] * q.0[2] + q.0[3] * q.0[3]).sqrt();
    if len > SMALL_NUMBER && len.is_finite() {
        FQuat([q.0[0] / len, q.0[1] / len, q.0[2] / len, q.0[3] / len])
    } else {
        FQuat([0.0, 0.0, 0.0, 1.0])
    }
}

/// Integrate an infinitesimal angular delta `dq` onto orientation quaternion `q`.
fn apply_angular_delta(q: FQuat, dq: FVector) -> FQuat {
    let angle = magnitude(dq);
    if angle <= SMALL_NUMBER || !angle.is_finite() {
        return q;
    }
    let half = 0.5 * angle;
    let (s, c) = half.sin_cos();
    let k = s / angle;
    let delta = FQuat([dq[0] * k, dq[1] * k, dq[2] * k, c]);
    normalize_quat(delta.compose(q))
}

/// Sub-step descriptor matching UE 6 `FSubStepInfo`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSubStepInfo {
    pub step: usize,
    pub max_steps: usize,
    pub pseudo_fraction: f64,
}

impl Default for FSubStepInfo {
    /// Construct a single full-frame substep descriptor.
    fn default() -> Self {
        Self {
            step: 0,
            max_steps: 1,
            pseudo_fraction: 1.0,
        }
    }
}

/// Kinematic target state applied to kinematic particles during integration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FKinematicTargetState {
    pub target_position: FVector,
    pub target_rotation: FQuat,
    pub active: bool,
}

/// Solver iteration and collision tuning matching UE 6 `FPBDRigidsEvolutionGBF` defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FPBDRigidsEvolutionGBFConfig {
    pub num_position_iterations: usize,
    pub num_velocity_iterations: usize,
    pub num_projection_iterations: usize,
    pub collision_cull_distance: f64,
    pub collision_max_push_out_velocity: f64,
    pub restitution_threshold: f64,
    pub linear_damping: f64,
    pub angular_damping: f64,
    pub max_linear_velocity: f64,
    pub max_angular_velocity: f64,
    pub static_friction: f64,
    pub dynamic_friction: f64,
    pub restitution: f64,
    pub shock_propagation_alpha: f64,
    pub use_split_impulse: bool,
    pub smoothed_position_lerp_rate: f64,
}

impl Default for FPBDRigidsEvolutionGBFConfig {
    /// Build default solver configuration matching UE 6 `FPBDRigidsEvolutionGBF` constants.
    fn default() -> Self {
        Self {
            num_position_iterations: 8,
            num_velocity_iterations: 2,
            num_projection_iterations: 1,
            collision_cull_distance: 3.0,
            collision_max_push_out_velocity: 1000.0,
            restitution_threshold: 100.0,
            linear_damping: 0.01,
            angular_damping: 0.05,
            max_linear_velocity: -1.0,
            max_angular_velocity: 1000.0,
            static_friction: 0.5,
            dynamic_friction: 0.4,
            restitution: 0.2,
            shock_propagation_alpha: 0.5,
            use_split_impulse: false,
            smoothed_position_lerp_rate: 0.3,
        }
    }
}

/// Diagnostic counters captured after each evolution step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FEvolutionStepStats {
    pub active_particles: usize,
    pub sleeping_particles: usize,
    pub broadphase_pairs: usize,
    pub active_contacts: usize,
    pub island_count: usize,
}

/// Internal pairwise contact entry linking two particle indices and a `FPBDCollisionSolver`.
#[derive(Clone, Debug)]
struct FActiveCollisionPair {
    a: usize,
    b: usize,
    level: usize,
    solver: FPBDCollisionSolver,
}

/// Gravity-Based-Forces rigid-body evolution matching UE 6 `Chaos::FPBDRigidsEvolutionGBF`.
#[derive(Clone, Debug)]
pub struct FPBDRigidsEvolutionGBF {
    pub particles: FPBDRigidParticles,
    pub gravity: FVector,
    pub config: FPBDRigidsEvolutionGBFConfig,
    pub sleep_manager: FPBDIslandManager,
    external_forces: Vec<FVector>,
    external_torques: Vec<FVector>,
    kinematic_targets: Vec<FKinematicTargetState>,
    v_smooth: Vec<FVector>,
    w_smooth: Vec<FVector>,
    inertia_conditioning_scale: Vec<f64>,
    pub last_stats: FEvolutionStepStats,
    pub simulation_time: f64,
}

impl FPBDRigidsEvolutionGBF {
    /// Construct an empty GBF rigid-body evolution with validated gravity and solver defaults.
    pub fn new(gravity: FVector, config: FPBDRigidsEvolutionGBFConfig) -> Result<Self, String> {
        if !gravity.iter().all(|v| v.is_finite()) {
            return Err(format!("Invalid GBF gravity vector {gravity:?}"));
        }
        let sleep_manager = FPBDIslandManager::new(0.05, 0.05, 0.5)
            .map_err(|e| format!("Failed to initialize island manager: {e}"))?;
        Ok(Self {
            particles: FPBDRigidParticles::new(),
            gravity,
            config,
            sleep_manager,
            external_forces: Vec::new(),
            external_torques: Vec::new(),
            kinematic_targets: Vec::new(),
            v_smooth: Vec::new(),
            w_smooth: Vec::new(),
            inertia_conditioning_scale: Vec::new(),
            last_stats: FEvolutionStepStats::default(),
            simulation_time: 0.0,
        })
    }

    /// Add a dynamic rigid particle and initialize its auxiliary GBF solver channels.
    pub fn add_dynamic(
        &mut self,
        shape: FCollisionShape,
        mass: f64,
        position: FVector,
        rotation: FQuat,
    ) -> Result<usize, String> {
        let idx = self
            .particles
            .add_dynamic(shape, mass, position, rotation)?;
        self.push_auxiliary_state(position, rotation);
        Ok(idx)
    }

    /// Add a static/kinematic rigid particle and initialize its auxiliary GBF solver channels.
    pub fn add_static(
        &mut self,
        shape: FCollisionShape,
        position: FVector,
        rotation: FQuat,
    ) -> Result<usize, String> {
        let idx = self.particles.add_static(shape, position, rotation)?;
        self.push_auxiliary_state(position, rotation);
        Ok(idx)
    }

    /// Queue a world-space force to be integrated during the next step on particle `index`.
    pub fn add_force(&mut self, index: usize, force: FVector) -> Result<(), String> {
        let slot = self
            .external_forces
            .get_mut(index)
            .ok_or("Particle index out of range for add_force")?;
        *slot = add(*slot, force);
        if let Some(p) = self.particles.get_mut(index) {
            p.wake();
        }
        Ok(())
    }

    /// Queue a world-space torque to be integrated during the next step on particle `index`.
    pub fn add_torque(&mut self, index: usize, torque: FVector) -> Result<(), String> {
        let slot = self
            .external_torques
            .get_mut(index)
            .ok_or("Particle index out of range for add_torque")?;
        *slot = add(*slot, torque);
        if let Some(p) = self.particles.get_mut(index) {
            p.wake();
        }
        Ok(())
    }

    /// Set a kinematic target transform for a static/kinematic particle.
    pub fn set_kinematic_target(
        &mut self,
        index: usize,
        target_position: FVector,
        target_rotation: FQuat,
    ) -> Result<(), String> {
        let slot = self
            .kinematic_targets
            .get_mut(index)
            .ok_or("Particle index out of range for set_kinematic_target")?;
        slot.target_position = target_position;
        slot.target_rotation = normalize_quat(target_rotation);
        slot.active = true;
        Ok(())
    }

    /// Set linear and angular velocity, resetting sleep smoothing and waking dynamic particles.
    pub fn set_particle_velocities(
        &mut self,
        index: usize,
        linear_velocity: FVector,
        angular_velocity: FVector,
    ) -> Result<(), String> {
        let p = self
            .particles
            .get_mut(index)
            .ok_or("Particle index out of range")?;
        p.linear_velocity = linear_velocity;
        p.angular_velocity = angular_velocity;
        if p.is_dynamic() {
            self.v_smooth[index] = linear_velocity;
            self.w_smooth[index] = angular_velocity;
            if magnitude(linear_velocity) > SMALL_NUMBER
                || magnitude(angular_velocity) > SMALL_NUMBER
            {
                p.wake();
            }
        }
        Ok(())
    }

    /// Compute inertia conditioning inverse-inertia scales for tall or thin bodies.
    pub fn update_inertia_conditioning(&mut self, max_inv_inertia_ratio: f64) {
        let ratio_limit = max_inv_inertia_ratio.max(1.0);
        for (idx, p) in self.particles.iter().enumerate() {
            if !p.is_dynamic() {
                self.inertia_conditioning_scale[idx] = 1.0;
                continue;
            }
            let d = [
                p.inverse_inertia_local[0][0].abs(),
                p.inverse_inertia_local[1][1].abs(),
                p.inverse_inertia_local[2][2].abs(),
            ];
            let max_d = d[0].max(d[1]).max(d[2]);
            let min_d = d[0].min(d[1]).min(d[2]).max(SMALL_NUMBER);
            let ratio = max_d / min_d;
            self.inertia_conditioning_scale[idx] = if ratio > ratio_limit {
                (ratio_limit / ratio).clamp(0.1, 1.0)
            } else {
                1.0
            };
        }
    }

    /// Advance the simulation by `dt`, splitting into uniform substeps capped by `max_sub_step_dt`.
    pub fn advance(
        &mut self,
        dt: f64,
        max_sub_step_dt: f64,
        max_sub_steps: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(format!("Invalid GBF advance dt {dt}"));
        }
        let step_cap = if max_sub_step_dt > 0.0 {
            max_sub_step_dt
        } else {
            dt
        };
        let steps = ((dt / step_cap).ceil() as usize).clamp(1, max_sub_steps.max(1));
        let sub_dt = dt / (steps as f64);
        for step in 0..steps {
            let info = FSubStepInfo {
                step,
                max_steps: steps,
                pseudo_fraction: (step + 1) as f64 / (steps as f64),
            };
            self.advance_one_time_step(sub_dt, info)?;
        }
        Ok(())
    }

    /// Execute one full UE 6 GBF physics step matching `AdvanceOneTimeStepImpl`.
    pub fn advance_one_time_step(
        &mut self,
        dt: f64,
        sub_step_info: FSubStepInfo,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0.0 {
            return Err(format!("Invalid GBF substep dt {dt}"));
        }
        self.integrate(dt)?;
        self.apply_kinematic_targets(dt, sub_step_info.pseudo_fraction)?;
        let (broadphase_pairs, mut pairs) = self.detect_collisions(dt)?;
        let island_count = self.assign_shock_levels(&mut pairs);
        self.solve_constraints(dt, &mut pairs)?;
        self.update_sleep_and_stats(dt, broadphase_pairs, &pairs, island_count)?;
        self.simulation_time += dt;
        Ok(())
    }

    /// Integrate gravity, external forces/torques, ether drag, and semi-implicit positions.
    fn integrate(&mut self, dt: f64) -> Result<(), String> {
        let lin_drag = (1.0 - self.config.linear_damping * dt).clamp(0.0, 1.0);
        let ang_drag = (1.0 - self.config.angular_damping * dt).clamp(0.0, 1.0);
        let max_v = self.config.max_linear_velocity;
        let max_w = self.config.max_angular_velocity;

        for (idx, p) in self.particles.particles_mut().iter_mut().enumerate() {
            let f = std::mem::take(&mut self.external_forces[idx]);
            let t = std::mem::take(&mut self.external_torques[idx]);
            if !p.is_dynamic() || p.sleeping {
                continue;
            }
            let acc = add(self.gravity, scale(f, p.inverse_mass));
            p.linear_velocity = scale(add(p.linear_velocity, scale(acc, dt)), lin_drag);
            let inv_i = p.world_inverse_inertia();
            let alpha = [
                inv_i[0][0] * t[0] + inv_i[0][1] * t[1] + inv_i[0][2] * t[2],
                inv_i[1][0] * t[0] + inv_i[1][1] * t[1] + inv_i[1][2] * t[2],
                inv_i[2][0] * t[0] + inv_i[2][1] * t[1] + inv_i[2][2] * t[2],
            ];
            p.angular_velocity = scale(add(p.angular_velocity, scale(alpha, dt)), ang_drag);

            if max_v > 0.0 {
                let v_len = magnitude(p.linear_velocity);
                if v_len > max_v {
                    p.linear_velocity = scale(p.linear_velocity, max_v / v_len);
                }
            }
            if max_w > 0.0 {
                let w_len = magnitude(p.angular_velocity);
                if w_len > max_w {
                    p.angular_velocity = scale(p.angular_velocity, max_w / w_len);
                }
            }
            p.integrate_position(dt)?;
        }
        Ok(())
    }

    /// Advance kinematic particles toward their active kinematic targets.
    fn apply_kinematic_targets(&mut self, dt: f64, fraction: f64) -> Result<(), String> {
        let inv_dt = 1.0 / dt;
        let frac = fraction.clamp(0.0, 1.0);
        for (idx, p) in self.particles.particles_mut().iter_mut().enumerate() {
            let target = &mut self.kinematic_targets[idx];
            if !target.active || p.is_dynamic() {
                continue;
            }
            let next_pos = add(
                p.position,
                scale(sub(target.target_position, p.position), frac),
            );
            p.linear_velocity = scale(sub(next_pos, p.position), inv_dt);
            p.position = next_pos;
            p.rotation = target.target_rotation;
            p.update_bounds()?;
            if frac >= 1.0 - SMALL_NUMBER {
                target.active = false;
            }
        }
        Ok(())
    }

    /// Run AABB broadphase + one-shot manifold narrowphase and build `FPBDCollisionSolver` constraints.
    fn detect_collisions(&self, dt: f64) -> Result<(usize, Vec<FActiveCollisionPair>), String> {
        let bounds: Vec<(usize, crate::FAABB3)> = self
            .particles
            .iter()
            .enumerate()
            .map(|(idx, p)| (idx, p.bounds))
            .collect();
        let tree = FAABBTree::build(bounds)?;
        let mut candidate_pairs = Vec::new();
        for (idx, p) in self.particles.iter().enumerate() {
            tree.overlap(&p.bounds, |payload, _| {
                if payload > idx {
                    candidate_pairs.push((idx, payload));
                }
                true
            });
        }
        candidate_pairs.sort_unstable();
        candidate_pairs.dedup();
        let broadphase_count = candidate_pairs.len();

        let mut active = Vec::new();
        for (a, b) in candidate_pairs {
            let pa = &self.particles.particles()[a];
            let pb = &self.particles.particles()[b];
            if !pa.is_dynamic() && !pb.is_dynamic() {
                continue;
            }
            if (!pa.is_dynamic() || pa.sleeping) && (!pb.is_dynamic() || pb.sleeping) {
                continue;
            }
            let Some(manifold) = collide(&pa.shape, &pa.transform(), &pb.shape, &pb.transform())?
            else {
                continue;
            };
            if manifold.points.is_empty() {
                continue;
            }
            // collide() normal points from a -> b; bind (body0 = b, body1 = a) so +normal pushes body0.
            let solver = self.build_pair_solver(pb, pa, &manifold, dt);
            active.push(FActiveCollisionPair {
                a: b,
                b: a,
                level: 0,
                solver,
            });
        }
        Ok((broadphase_count, active))
    }

    /// Construct a configured `FPBDCollisionSolver` from one narrowphase contact manifold.
    fn build_pair_solver(
        &self,
        body0_particle: &FPBDRigidParticle,
        body1_particle: &FPBDRigidParticle,
        manifold: &FContactPointManifold,
        _dt: f64,
    ) -> FPBDCollisionSolver {
        let mut solver = FPBDCollisionSolver::new();
        solver.settings.velocity_average_point_enabled = manifold.points.len() > 1;
        solver.set_friction(
            self.config.static_friction,
            self.config.dynamic_friction,
            self.config.dynamic_friction,
            0.0,
        );
        solver.set_solver_bodies(
            FConstraintSolverBody::from_particle(body0_particle),
            FConstraintSolverBody::from_particle(body1_particle),
        );
        let (tu, tv) = build_orthonormal_tangents(manifold.normal);
        for cp in &manifold.points {
            let r0 = sub(cp.location, body0_particle.position);
            let r1 = sub(cp.location, body1_particle.position);
            let v0 = add(
                body0_particle.linear_velocity,
                cross_vec(body0_particle.angular_velocity, r0),
            );
            let v1 = add(
                body1_particle.linear_velocity,
                cross_vec(body1_particle.angular_velocity, r1),
            );
            let vn = dot(sub(v0, v1), manifold.normal);
            let target_vn = if vn < -self.config.restitution_threshold {
                -self.config.restitution * vn
            } else {
                0.0
            };
            solver.add_manifold_point(FManifoldPointInit {
                relative_contact_position_0: r0,
                relative_contact_position_1: r1,
                contact_normal: manifold.normal,
                contact_tangent_u: tu,
                contact_tangent_v: tv,
                contact_delta_normal: cp.separation,
                contact_delta_tangent_u: 0.0,
                contact_delta_tangent_v: 0.0,
                contact_target_velocity_normal: target_vn,
                contact_target_velocity_tangent_u: 0.0,
                contact_target_velocity_tangent_v: 0.0,
                flags: FManifoldPointFlags {
                    split_impulse: self.config.use_split_impulse,
                    ..Default::default()
                },
            });
        }
        solver.finalize_manifold();
        solver
    }

    /// Assign bottom-up shock-propagation stack levels via BFS from static bodies and sort contacts.
    fn assign_shock_levels(&self, pairs: &mut [FActiveCollisionPair]) -> usize {
        let n = self.particles.len();
        let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        for (pidx, pair) in pairs.iter().enumerate() {
            adj[pair.a].push((pair.b, pidx));
            adj[pair.b].push((pair.a, pidx));
        }

        let mut particle_level = vec![usize::MAX; n];
        let mut queue = VecDeque::new();
        for (idx, p) in self.particles.iter().enumerate() {
            if !p.is_dynamic() {
                particle_level[idx] = 0;
                queue.push_back(idx);
            }
        }
        while let Some(curr) = queue.pop_front() {
            let next_lvl = particle_level[curr].saturating_add(1);
            for &(nb, _) in &adj[curr] {
                if particle_level[nb] > next_lvl {
                    particle_level[nb] = next_lvl;
                    queue.push_back(nb);
                }
            }
        }
        for pair in pairs.iter_mut() {
            pair.level = particle_level[pair.a].min(particle_level[pair.b]);
        }
        pairs.sort_by_key(|p| (p.level, p.a, p.b));

        // Count connected dynamic islands for step stats.
        let mut visited = vec![false; n];
        let mut islands = 0usize;
        for idx in 0..n {
            if visited[idx] || !self.particles.particles()[idx].is_dynamic() {
                continue;
            }
            islands += 1;
            let mut stack = vec![idx];
            visited[idx] = true;
            while let Some(u) = stack.pop() {
                for &(v, _) in &adj[u] {
                    if !visited[v] && self.particles.particles()[v].is_dynamic() {
                        visited[v] = true;
                        stack.push(v);
                    }
                }
            }
        }
        islands
    }

    /// Execute Gauss-Seidel position and velocity iterations across all active contacts.
    fn solve_constraints(
        &mut self,
        dt: f64,
        pairs: &mut [FActiveCollisionPair],
    ) -> Result<(), String> {
        if pairs.is_empty() {
            return Ok(());
        }
        let max_push_out = if self.config.collision_max_push_out_velocity > 0.0 {
            self.config.collision_max_push_out_velocity * dt
        } else {
            0.0
        };

        // Gather shared solver bodies indexed by particle ID.
        let mut bodies: Vec<FConstraintSolverBody> = self
            .particles
            .iter()
            .enumerate()
            .map(|(idx, p)| {
                let mut body = FConstraintSolverBody::from_particle(p);
                let cond = self.inertia_conditioning_scale[idx];
                if cond < 1.0 {
                    for row in &mut body.inv_i {
                        for val in row {
                            *val *= cond;
                        }
                    }
                }
                body
            })
            .collect();

        // Position-solve iterations with bottom-up shock-propagation mass scaling.
        let pos_iters = self.config.num_position_iterations.max(1);
        for iter in 0..pos_iters {
            let shock_active = self.config.shock_propagation_alpha > 0.0 && iter + 1 == pos_iters;
            for pair in pairs.iter_mut() {
                let mut b0 = bodies[pair.a];
                let b1 = bodies[pair.b];
                if shock_active {
                    let s = (1.0 - self.config.shock_propagation_alpha).clamp(0.1, 1.0);
                    if b0.is_dynamic() && b1.is_dynamic() {
                        b0.inv_m_scale = s;
                    }
                }
                pair.solver.set_solver_bodies(b0, b1);
                pair.solver.update_mass();
                pair.solver.solve_position_with_friction(max_push_out);
                let mut out0 = pair.solver.bodies[0];
                let mut out1 = pair.solver.bodies[1];
                out0.inv_m_scale = 1.0;
                out1.inv_m_scale = 1.0;
                bodies[pair.a] = out0;
                bodies[pair.b] = out1;
            }
        }

        // Derive implicit post-position-solve velocities before the velocity pass.
        for body in &mut bodies {
            body.update_implicit_velocity(dt);
        }

        // Velocity-solve iterations (restitution + dynamic Coulomb friction).
        let vel_iters = self.config.num_velocity_iterations.max(1);
        for _ in 0..vel_iters {
            for pair in pairs.iter_mut() {
                pair.solver
                    .set_solver_bodies(bodies[pair.a], bodies[pair.b]);
                pair.solver.update_mass();
                pair.solver.solve_velocity(dt, true);
                bodies[pair.a] = pair.solver.bodies[0];
                bodies[pair.b] = pair.solver.bodies[1];
            }
        }

        // Scatter solved transforms and velocities back to rigid particles.
        for (idx, body) in bodies.iter().enumerate() {
            if let Some(p) = self.particles.get_mut(idx)
                && body.is_dynamic()
                && p.is_dynamic()
            {
                let total_dp = add(body.dp, body.cp);
                let total_dq = add(body.dq, body.cq);
                p.position = add(p.position, total_dp);
                p.rotation = apply_angular_delta(p.rotation, total_dq);
                p.linear_velocity = body.v;
                p.angular_velocity = body.w;
                p.update_bounds()?;
            }
        }
        Ok(())
    }

    /// Update smoothed velocities, island sleep state, and diagnostic counters.
    fn update_sleep_and_stats(
        &mut self,
        dt: f64,
        broadphase_pairs: usize,
        pairs: &[FActiveCollisionPair],
        island_count: usize,
    ) -> Result<(), String> {
        let rate = self.config.smoothed_position_lerp_rate.clamp(0.0, 1.0);
        for (idx, p) in self.particles.iter().enumerate() {
            if p.is_dynamic() && !p.sleeping {
                self.v_smooth[idx] = add(
                    scale(self.v_smooth[idx], 1.0 - rate),
                    scale(p.linear_velocity, rate),
                );
                self.w_smooth[idx] = add(
                    scale(self.w_smooth[idx], 1.0 - rate),
                    scale(p.angular_velocity, rate),
                );
            }
        }
        let contact_edges: Vec<(usize, usize)> = pairs.iter().map(|p| (p.a, p.b)).collect();
        self.sleep_manager
            .rebuild(&self.particles, &contact_edges)?;
        self.sleep_manager.update(&mut self.particles, dt)?;

        let mut active_particles = 0usize;
        let mut sleeping_particles = 0usize;
        for p in self.particles.iter() {
            if p.is_dynamic() {
                if p.sleeping {
                    sleeping_particles += 1;
                } else {
                    active_particles += 1;
                }
            }
        }
        let mut islands_seen: BTreeMap<usize, ()> = BTreeMap::new();
        for p in pairs {
            islands_seen.insert(p.level, ());
        }
        self.last_stats = FEvolutionStepStats {
            active_particles,
            sleeping_particles,
            broadphase_pairs,
            active_contacts: pairs.len(),
            island_count: island_count.max(islands_seen.len()),
        };
        Ok(())
    }

    /// Append synchronized default auxiliary channels for a newly added particle.
    fn push_auxiliary_state(&mut self, position: FVector, rotation: FQuat) {
        self.external_forces.push([0.0; 3]);
        self.external_torques.push([0.0; 3]);
        self.kinematic_targets.push(FKinematicTargetState {
            target_position: position,
            target_rotation: rotation,
            active: false,
        });
        self.v_smooth.push([0.0; 3]);
        self.w_smooth.push([0.0; 3]);
        self.inertia_conditioning_scale.push(1.0);
    }
}

/// Cross product helper for velocity-at-contact lever arms.
fn cross_vec(a: FVector, b: FVector) -> FVector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
