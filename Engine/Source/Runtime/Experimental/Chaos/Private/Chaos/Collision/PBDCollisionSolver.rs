//! Quasi-PBD rigid-body contact position and velocity solver matching UE 6 `FPBDCollisionSolver`.

use ue_core::transform::FVector;

pub use crate::pbd_rigids_evolution::solver_body::FConstraintSolverBody;

const SMALL_NUMBER: f64 = 1e-8;
const KINDA_SMALL_NUMBER: f64 = 1e-4;
const ZERO_MASS_THRESHOLD: f64 = 1e-12;

/// Compute the dot product of two 3D vectors.
fn dot(a: FVector, b: FVector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Compute the cross product of two 3D vectors.
fn cross(a: FVector, b: FVector) -> FVector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Add two 3D vectors component-wise.
fn add(a: FVector, b: FVector) -> FVector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Subtract two 3D vectors component-wise.
fn sub(a: FVector, b: FVector) -> FVector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Scale a 3D vector by a scalar.
fn scale(v: FVector, s: f64) -> FVector {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// Multiply a 3x3 matrix by a 3D vector.
fn mat3_mul_vec(m: [[f64; 3]; 3], v: FVector) -> FVector {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Construct an orthonormal tangent basis `(U, V)` perpendicular to `normal`.
pub fn build_orthonormal_tangents(normal: FVector) -> (FVector, FVector) {
    let ref_axis = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let raw_u = cross(normal, ref_axis);
    let len_u = dot(raw_u, raw_u).sqrt();
    let tangent_u = if len_u > SMALL_NUMBER {
        scale(raw_u, 1.0 / len_u)
    } else {
        [0.0, 1.0, 0.0]
    };
    let tangent_v = cross(normal, tangent_u);
    (tangent_u, tangent_v)
}

/// Solver settings mirroring UE 6 `Chaos::CVars` for `FPBDCollisionSolver`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FPBDCollisionSolverSettings {
    pub position_static_friction_stiffness: f64,
    pub velocity_static_friction_stiffness: f64,
    pub velocity_friction_enabled: bool,
    pub velocity_average_point_enabled: bool,
    pub use_1d_friction: bool,
    pub split_impulse_retract_push_out: bool,
    pub skip_friction_at_zero_normal_impulse: bool,
}

impl Default for FPBDCollisionSolverSettings {
    /// Build default settings matching upstream UE 6 CVar defaults.
    fn default() -> Self {
        Self {
            position_static_friction_stiffness: 0.5,
            velocity_static_friction_stiffness: 1.0,
            velocity_friction_enabled: true,
            velocity_average_point_enabled: false,
            use_1d_friction: false,
            split_impulse_retract_push_out: false,
            skip_friction_at_zero_normal_impulse: false,
        }
    }
}

/// Per-point solver control flags matching UE 6 `FPBDCollisionSolverManifoldPoint::FFlags`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FManifoldPointFlags {
    pub disable_position_solve: bool,
    pub disable_velocity_solve: bool,
    pub disable_friction: bool,
    pub split_impulse: bool,
}

/// Initialization parameters for one manifold point in `FPBDCollisionSolver`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FManifoldPointInit {
    pub relative_contact_position_0: FVector,
    pub relative_contact_position_1: FVector,
    pub contact_normal: FVector,
    pub contact_tangent_u: FVector,
    pub contact_tangent_v: FVector,
    pub contact_delta_normal: f64,
    pub contact_delta_tangent_u: f64,
    pub contact_delta_tangent_v: f64,
    pub contact_target_velocity_normal: f64,
    pub contact_target_velocity_tangent_u: f64,
    pub contact_target_velocity_tangent_v: f64,
    pub flags: FManifoldPointFlags,
}

/// Precomputed per-contact state matching UE 6 `FPBDCollisionSolverManifoldPoint`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FPBDCollisionSolverManifoldPoint {
    pub relative_contact_points: [FVector; 2],
    pub contact_normal: FVector,
    pub contact_tangent_u: FVector,
    pub contact_tangent_v: FVector,
    pub contact_delta_normal: f64,
    pub contact_delta_tangent_u: f64,
    pub contact_delta_tangent_v: f64,
    pub contact_target_velocity_normal: f64,
    pub contact_target_velocity_tangent_u: f64,
    pub contact_target_velocity_tangent_v: f64,
    pub contact_rx_normal_0: FVector,
    pub contact_rx_normal_1: FVector,
    pub contact_rx_tangent_u_0: FVector,
    pub contact_rx_tangent_v_0: FVector,
    pub contact_rx_tangent_u_1: FVector,
    pub contact_rx_tangent_v_1: FVector,
    pub contact_normal_angular_0: FVector,
    pub contact_tangent_u_angular_0: FVector,
    pub contact_tangent_v_angular_0: FVector,
    pub contact_normal_angular_1: FVector,
    pub contact_tangent_u_angular_1: FVector,
    pub contact_tangent_v_angular_1: FVector,
    pub contact_mass_normal: f64,
    pub contact_mass_tangent_u: f64,
    pub contact_mass_tangent_v: f64,
    pub net_push_out_normal: f64,
    pub net_push_out_tangent_u: f64,
    pub net_push_out_tangent_v: f64,
    pub net_impulse_normal: f64,
    pub net_impulse_tangent_u: f64,
    pub net_impulse_tangent_v: f64,
    pub net_soft_push_out_normal: f64,
    pub static_friction_ratio: f64,
    pub flags: FManifoldPointFlags,
}

impl FPBDCollisionSolverManifoldPoint {
    /// Return momentum-carrying normal pushout (zero when split impulse is active).
    pub fn net_push_out_normal_with_momentum(&self) -> f64 {
        if self.flags.split_impulse {
            0.0
        } else {
            self.net_push_out_normal
        }
    }
}

/// Pairwise quasi-PBD collision solver matching UE 6 `Chaos::Private::FPBDCollisionSolver`.
#[derive(Clone, Debug)]
pub struct FPBDCollisionSolver {
    pub settings: FPBDCollisionSolverSettings,
    pub static_friction: f64,
    pub dynamic_friction: f64,
    pub velocity_friction: f64,
    pub min_max_friction_pushout: f64,
    pub stiffness: f64,
    pub soft_phi: f64,
    pub bodies: [FConstraintSolverBody; 2],
    inv_ms: [f64; 2],
    pub manifold_points: Vec<FPBDCollisionSolverManifoldPoint>,
}

impl Default for FPBDCollisionSolver {
    /// Construct an initialized collision solver with safe UE 6 defaults.
    fn default() -> Self {
        Self::new()
    }
}

impl FPBDCollisionSolver {
    /// Construct an initialized collision solver with default settings and stiffness `1.0`.
    pub fn new() -> Self {
        Self {
            settings: FPBDCollisionSolverSettings::default(),
            static_friction: 0.0,
            dynamic_friction: 0.0,
            velocity_friction: 0.0,
            min_max_friction_pushout: 0.0,
            stiffness: 1.0,
            soft_phi: 0.0,
            bodies: [FConstraintSolverBody::static_body(); 2],
            inv_ms: [0.0, 0.0],
            manifold_points: Vec::new(),
        }
    }

    /// Configure static, dynamic, velocity friction and minimum friction normal pushout floor.
    pub fn set_friction(
        &mut self,
        static_friction: f64,
        dynamic_friction: f64,
        velocity_friction: f64,
        min_max_friction_pushout: f64,
    ) {
        self.static_friction = static_friction.max(0.0);
        self.dynamic_friction = dynamic_friction.max(0.0);
        self.velocity_friction = velocity_friction.max(0.0);
        self.min_max_friction_pushout = min_max_friction_pushout.max(0.0);
    }

    /// Bind the two solver bodies for this contact constraint.
    pub fn set_solver_bodies(
        &mut self,
        body0: FConstraintSolverBody,
        body1: FConstraintSolverBody,
    ) {
        self.bodies = [body0, body1];
    }

    /// Clear all manifold points while keeping body bindings and material parameters.
    pub fn reset_manifold(&mut self) {
        self.manifold_points.clear();
    }

    /// Add and initialize a manifold point with lever arms and initial deltas.
    pub fn add_manifold_point(&mut self, init: FManifoldPointInit) -> usize {
        let r0 = init.relative_contact_position_0;
        let r1 = init.relative_contact_position_1;
        let n = init.contact_normal;
        let u = init.contact_tangent_u;
        let v = init.contact_tangent_v;
        let point = FPBDCollisionSolverManifoldPoint {
            relative_contact_points: [r0, r1],
            contact_normal: n,
            contact_tangent_u: u,
            contact_tangent_v: v,
            contact_delta_normal: init.contact_delta_normal,
            contact_delta_tangent_u: init.contact_delta_tangent_u,
            contact_delta_tangent_v: init.contact_delta_tangent_v,
            contact_target_velocity_normal: init.contact_target_velocity_normal,
            contact_target_velocity_tangent_u: init.contact_target_velocity_tangent_u,
            contact_target_velocity_tangent_v: init.contact_target_velocity_tangent_v,
            contact_rx_normal_0: cross(r0, n),
            contact_rx_tangent_u_0: cross(r0, u),
            contact_rx_tangent_v_0: cross(r0, v),
            contact_rx_normal_1: cross(r1, n),
            contact_rx_tangent_u_1: cross(r1, u),
            contact_rx_tangent_v_1: cross(r1, v),
            flags: init.flags,
            ..FPBDCollisionSolverManifoldPoint::default()
        };
        self.manifold_points.push(point);
        self.manifold_points.len() - 1
    }

    /// Finalize all manifold points by precomputing effective normal and tangential contact masses.
    pub fn finalize_manifold(&mut self) {
        self.update_mass();
    }

    /// Recompute normal and tangential inverse effective masses for all manifold points.
    pub fn update_mass(&mut self) {
        let (inv_m0, inv_i0, inv_m1, inv_i1) = self.dynamic_mass_properties();
        self.inv_ms = [inv_m0, inv_m1];
        let dyn0 = inv_m0 > ZERO_MASS_THRESHOLD;
        let dyn1 = inv_m1 > ZERO_MASS_THRESHOLD;

        for mp in &mut self.manifold_points {
            let mut inv_mass_n = 0.0;
            let mut inv_mass_u = 0.0;
            let mut inv_mass_v = 0.0;

            if dyn0 {
                mp.contact_normal_angular_0 = mat3_mul_vec(inv_i0, mp.contact_rx_normal_0);
                mp.contact_tangent_u_angular_0 = mat3_mul_vec(inv_i0, mp.contact_rx_tangent_u_0);
                mp.contact_tangent_v_angular_0 = mat3_mul_vec(inv_i0, mp.contact_rx_tangent_v_0);

                inv_mass_n += dot(mp.contact_rx_normal_0, mp.contact_normal_angular_0) + inv_m0;
                inv_mass_u +=
                    dot(mp.contact_rx_tangent_u_0, mp.contact_tangent_u_angular_0) + inv_m0;
                inv_mass_v +=
                    dot(mp.contact_rx_tangent_v_0, mp.contact_tangent_v_angular_0) + inv_m0;
            }
            if dyn1 {
                mp.contact_normal_angular_1 = mat3_mul_vec(inv_i1, mp.contact_rx_normal_1);
                mp.contact_tangent_u_angular_1 = mat3_mul_vec(inv_i1, mp.contact_rx_tangent_u_1);
                mp.contact_tangent_v_angular_1 = mat3_mul_vec(inv_i1, mp.contact_rx_tangent_v_1);

                inv_mass_n += dot(mp.contact_rx_normal_1, mp.contact_normal_angular_1) + inv_m1;
                inv_mass_u +=
                    dot(mp.contact_rx_tangent_u_1, mp.contact_tangent_u_angular_1) + inv_m1;
                inv_mass_v +=
                    dot(mp.contact_rx_tangent_v_1, mp.contact_tangent_v_angular_1) + inv_m1;
            }

            mp.contact_mass_normal = if inv_mass_n > SMALL_NUMBER {
                1.0 / inv_mass_n
            } else {
                0.0
            };
            mp.contact_mass_tangent_u = if inv_mass_u > SMALL_NUMBER {
                1.0 / inv_mass_u
            } else {
                0.0
            };
            mp.contact_mass_tangent_v = if inv_mass_v > SMALL_NUMBER {
                1.0 / inv_mass_v
            } else {
                0.0
            };
        }
    }

    /// Recompute only the normal effective contact mass (used when friction is inactive).
    pub fn update_mass_normal(&mut self) {
        let (inv_m0, inv_i0, inv_m1, inv_i1) = self.dynamic_mass_properties();
        self.inv_ms = [inv_m0, inv_m1];
        let dyn0 = inv_m0 > ZERO_MASS_THRESHOLD;
        let dyn1 = inv_m1 > ZERO_MASS_THRESHOLD;

        for mp in &mut self.manifold_points {
            let mut inv_mass_n = 0.0;
            if dyn0 {
                mp.contact_normal_angular_0 = mat3_mul_vec(inv_i0, mp.contact_rx_normal_0);
                inv_mass_n += dot(mp.contact_rx_normal_0, mp.contact_normal_angular_0) + inv_m0;
            }
            if dyn1 {
                mp.contact_normal_angular_1 = mat3_mul_vec(inv_i1, mp.contact_rx_normal_1);
                inv_mass_n += dot(mp.contact_rx_normal_1, mp.contact_normal_angular_1) + inv_m1;
            }
            mp.contact_mass_normal = if inv_mass_n > SMALL_NUMBER {
                1.0 / inv_mass_n
            } else {
                0.0
            };
        }
    }

    /// Execute one position-solve iteration along contact normals only.
    pub fn solve_position_no_friction(&mut self, max_push_out: f64) {
        let count = self.manifold_points.len();
        for idx in 0..count {
            if self.manifold_points[idx].flags.disable_position_solve {
                continue;
            }
            let corr = self.calculate_contact_position_correction_normal(idx, max_push_out);
            let hard_err = self.manifold_points[idx].contact_delta_normal + corr - self.soft_phi;
            if hard_err < 0.0 || self.manifold_points[idx].net_push_out_normal > SMALL_NUMBER {
                self.apply_position_correction_normal(idx, hard_err);
            }
        }
    }

    /// Execute one position-solve iteration along contact normals followed by tangential friction.
    pub fn solve_position_with_friction(&mut self, max_push_out: f64) {
        self.solve_position_no_friction(max_push_out);
        let friction_stiffness = self.stiffness * self.settings.position_static_friction_stiffness;
        if friction_stiffness <= 0.0 {
            return;
        }
        let count = self.manifold_points.len();
        for idx in 0..count {
            let mp = self.manifold_points[idx];
            if mp.flags.disable_friction || mp.flags.disable_position_solve {
                continue;
            }
            let total_push_out_n =
                mp.net_push_out_normal_with_momentum() + mp.net_soft_push_out_normal;
            let friction_max_push_out = self.min_max_friction_pushout.max(total_push_out_n);
            let apply_friction = friction_max_push_out > 0.0
                || mp.net_push_out_tangent_u != 0.0
                || mp.net_push_out_tangent_v != 0.0;
            if apply_friction {
                let (du, dv) = self.calculate_contact_position_error_tangential(idx);
                self.apply_position_correction_tangential(
                    idx,
                    friction_stiffness,
                    friction_max_push_out,
                    du,
                    dv,
                );
            }
        }
    }

    /// Execute one velocity-solve iteration with optional restitution average-point pass and friction.
    pub fn solve_velocity(&mut self, dt: f64, apply_dynamic_friction: bool) {
        if self.manifold_points.len() > 1 && self.settings.velocity_average_point_enabled {
            self.solve_velocity_average(dt);
        }

        let dyn_friction =
            if apply_dynamic_friction && dt > 0.0 && self.settings.velocity_friction_enabled {
                self.velocity_friction
            } else {
                0.0
            };

        let count = self.manifold_points.len();
        for idx in 0..count {
            let mp = self.manifold_points[idx];
            if mp.flags.disable_velocity_solve {
                continue;
            }
            let solve_normal = mp.net_push_out_normal_with_momentum() > 0.0
                || mp.flags.disable_position_solve
                || (mp.flags.split_impulse && mp.contact_delta_normal < 0.0);
            let solve_tangent = dyn_friction > 0.0
                && (solve_normal
                    || mp.contact_delta_normal < self.soft_phi
                    || mp.net_soft_push_out_normal > 0.0)
                && !mp.flags.disable_friction;

            if !(solve_normal || solve_tangent) {
                continue;
            }
            let min_impulse_n = if dt > 0.0 {
                (-(mp.net_push_out_normal_with_momentum() + mp.net_soft_push_out_normal) / dt)
                    .min(0.0)
            } else {
                0.0
            };
            if solve_tangent {
                let (mut vn, vu, mut vv) = self.calculate_contact_velocity_error(idx);
                if self.settings.use_1d_friction {
                    vv = 0.0;
                }
                if !solve_normal {
                    vn = 0.0;
                }
                self.apply_velocity_correction(idx, dt, dyn_friction, vn, vu, vv, min_impulse_n);
            } else if solve_normal {
                let vn = self.calculate_contact_velocity_error_normal(idx);
                self.apply_velocity_correction_normal(idx, vn, min_impulse_n);
            }
        }
    }

    /// Execute a friction-only velocity pass bounded by normal impulses accumulated so far.
    pub fn solve_velocity_friction_only(&mut self, dt: f64) {
        let dyn_friction = self.velocity_friction;
        if dyn_friction <= 0.0 || dt <= 0.0 {
            return;
        }
        let tangent_v_scale = if self.settings.use_1d_friction {
            0.0
        } else {
            1.0
        };
        let count = self.manifold_points.len();
        for idx in 0..count {
            let mp = self.manifold_points[idx];
            if mp.flags.disable_velocity_solve || mp.flags.disable_friction {
                continue;
            }
            let solve_normal = mp.net_push_out_normal_with_momentum() > 0.0
                || mp.flags.disable_position_solve
                || (mp.flags.split_impulse && mp.contact_delta_normal < 0.0);
            let solve_tangent = solve_normal
                || mp.contact_delta_normal < self.soft_phi
                || mp.net_soft_push_out_normal > 0.0;
            if !solve_tangent {
                continue;
            }
            let min_impulse_n =
                (-(mp.net_push_out_normal_with_momentum() + mp.net_soft_push_out_normal) / dt)
                    .min(0.0);
            let (_, vu, vv) = self.calculate_contact_velocity_error(idx);
            self.apply_velocity_correction(
                idx,
                dt,
                dyn_friction,
                0.0,
                vu,
                vv * tangent_v_scale,
                min_impulse_n,
            );
        }
    }

    /// Return shock-scaled inverse mass and inverse inertia for both solver bodies.
    fn dynamic_mass_properties(&self) -> (f64, [[f64; 3]; 3], f64, [[f64; 3]; 3]) {
        let (inv_m0, inv_i0) = if self.bodies[0].is_dynamic() {
            (
                self.bodies[0].effective_inv_m(),
                self.bodies[0].effective_inv_i(),
            )
        } else {
            (0.0, [[0.0; 3]; 3])
        };
        let (inv_m1, inv_i1) = if self.bodies[1].is_dynamic() {
            (
                self.bodies[1].effective_inv_m(),
                self.bodies[1].effective_inv_i(),
            )
        } else {
            (0.0, [[0.0; 3]; 3])
        };
        (inv_m0, inv_i0, inv_m1, inv_i1)
    }

    /// Return whether body index `0` or `1` is dynamic after mass update.
    fn is_dynamic(&self, body_idx: usize) -> bool {
        self.inv_ms[body_idx] > ZERO_MASS_THRESHOLD
    }

    /// Report whether a manifold point participates in velocity restitution solves.
    fn should_solve_velocity(&self, mp: &FPBDCollisionSolverManifoldPoint) -> bool {
        mp.net_push_out_normal_with_momentum() > 0.0
            || mp.net_soft_push_out_normal > 0.0
            || mp.contact_delta_normal < self.soft_phi
    }

    /// Linearized normal position delta produced by current accumulated body DP/DQ.
    fn calculate_contact_position_correction_normal(&self, idx: usize, max_push_out: f64) -> f64 {
        let mp = &self.manifold_points[idx];
        let b0 = &self.bodies[0];
        let b1 = &self.bodies[1];
        let mut delta = 0.0;
        if self.is_dynamic(0) && self.is_dynamic(1) {
            delta += dot(sub(b0.dp, b1.dp), mp.contact_normal);
            delta += dot(b0.dq, mp.contact_rx_normal_0);
            delta -= dot(b1.dq, mp.contact_rx_normal_1);
        } else if self.is_dynamic(0) {
            delta += dot(b0.dq, mp.contact_rx_normal_0);
            delta += dot(b0.dp, mp.contact_normal);
        } else if self.is_dynamic(1) {
            delta -= dot(b1.dq, mp.contact_rx_normal_1);
            delta -= dot(b1.dp, mp.contact_normal);
        }
        if max_push_out > 0.0 && delta < -max_push_out {
            delta = -max_push_out;
        }
        delta
    }

    /// Linearized tangential position error `(du, dv)` from current body DP/DQ.
    fn calculate_contact_position_error_tangential(&self, idx: usize) -> (f64, f64) {
        let mp = &self.manifold_points[idx];
        let b0 = &self.bodies[0];
        let b1 = &self.bodies[1];
        let mut du = mp.contact_delta_tangent_u;
        let mut dv = mp.contact_delta_tangent_v;
        if self.is_dynamic(0) && self.is_dynamic(1) {
            let dp = sub(b0.dp, b1.dp);
            du += dot(dp, mp.contact_tangent_u) + dot(b0.dq, mp.contact_rx_tangent_u_0)
                - dot(b1.dq, mp.contact_rx_tangent_u_1);
            dv += dot(dp, mp.contact_tangent_v) + dot(b0.dq, mp.contact_rx_tangent_v_0)
                - dot(b1.dq, mp.contact_rx_tangent_v_1);
        } else if self.is_dynamic(0) {
            du += dot(b0.dp, mp.contact_tangent_u) + dot(b0.dq, mp.contact_rx_tangent_u_0);
            dv += dot(b0.dp, mp.contact_tangent_v) + dot(b0.dq, mp.contact_rx_tangent_v_0);
        } else if self.is_dynamic(1) {
            du -= dot(b1.dp, mp.contact_tangent_u) + dot(b1.dq, mp.contact_rx_tangent_u_1);
            dv -= dot(b1.dp, mp.contact_tangent_v) + dot(b1.dq, mp.contact_rx_tangent_v_1);
        }
        (du, dv)
    }

    /// Compute normal and tangential contact velocity errors `(vn, vu, vv)`.
    fn calculate_contact_velocity_error(&self, idx: usize) -> (f64, f64, f64) {
        let mp = &self.manifold_points[idx];
        let b0 = &self.bodies[0];
        let b1 = &self.bodies[1];
        let rel_v = sub(b0.v, b1.v);
        let vn = -mp.contact_target_velocity_normal
            + dot(rel_v, mp.contact_normal)
            + dot(b0.w, mp.contact_rx_normal_0)
            - dot(b1.w, mp.contact_rx_normal_1);
        let vu = -mp.contact_target_velocity_tangent_u
            + dot(rel_v, mp.contact_tangent_u)
            + dot(b0.w, mp.contact_rx_tangent_u_0)
            - dot(b1.w, mp.contact_rx_tangent_u_1);
        let vv = -mp.contact_target_velocity_tangent_v
            + dot(rel_v, mp.contact_tangent_v)
            + dot(b0.w, mp.contact_rx_tangent_v_0)
            - dot(b1.w, mp.contact_rx_tangent_v_1);
        (vn, vu, vv)
    }

    /// Compute normal-only contact velocity error.
    fn calculate_contact_velocity_error_normal(&self, idx: usize) -> f64 {
        let mp = &self.manifold_points[idx];
        let b0 = &self.bodies[0];
        let b1 = &self.bodies[1];
        -mp.contact_target_velocity_normal
            + dot(sub(b0.v, b1.v), mp.contact_normal)
            + dot(b0.w, mp.contact_rx_normal_0)
            - dot(b1.w, mp.contact_rx_normal_1)
    }

    /// Apply unilateral normal positional pushout with optional split impulse and retraction.
    fn apply_position_correction_normal(&mut self, idx: usize, contact_delta_normal: f64) {
        let (raw_push, split_impulse, normal, ang0, ang1) = {
            let mp = &mut self.manifold_points[idx];
            let candidate = -self.stiffness * contact_delta_normal * mp.contact_mass_normal;
            let push = if mp.net_push_out_normal + candidate > 0.0 {
                candidate
            } else {
                -mp.net_push_out_normal
            };
            let accumulate =
                !mp.flags.split_impulse || self.settings.split_impulse_retract_push_out;
            if accumulate {
                mp.net_push_out_normal += push;
            }
            (
                push,
                mp.flags.split_impulse,
                mp.contact_normal,
                mp.contact_normal_angular_0,
                mp.contact_normal_angular_1,
            )
        };

        if self.is_dynamic(0) {
            let dx0 = scale(normal, self.inv_ms[0] * raw_push);
            let dr0 = scale(ang0, raw_push);
            if split_impulse {
                self.bodies[0].apply_position_correction_delta(dx0);
                self.bodies[0].apply_rotation_correction_delta(dr0);
            } else {
                self.bodies[0].apply_position_delta(dx0);
                self.bodies[0].apply_rotation_delta(dr0);
            }
        }
        if self.is_dynamic(1) {
            let dx1 = scale(normal, self.inv_ms[1] * -raw_push);
            let dr1 = scale(ang1, -raw_push);
            if split_impulse {
                self.bodies[1].apply_position_correction_delta(dx1);
                self.bodies[1].apply_rotation_correction_delta(dr1);
            } else {
                self.bodies[1].apply_position_delta(dx1);
                self.bodies[1].apply_rotation_delta(dr1);
            }
        }
    }

    /// Clamp a tangential pushout increment against the static/dynamic Coulomb friction cone.
    fn clamp_friction_cone(
        static_friction: f64,
        dynamic_friction: f64,
        max_friction_push_out: f64,
        push_u: &mut f64,
        push_v: &mut f64,
        net_u: &mut f64,
        net_v: &mut f64,
    ) -> f64 {
        let mut clamped_push_u = *push_u;
        let mut clamped_push_v = *push_v;
        let mut clamped_net_u = *net_u + *push_u;
        let mut clamped_net_v = *net_v + *push_v;
        let mut ratio = 1.0;

        if max_friction_push_out < KINDA_SMALL_NUMBER {
            clamped_push_u = -*net_u;
            clamped_push_v = -*net_v;
            clamped_net_u = 0.0;
            clamped_net_v = 0.0;
            ratio = 0.0;
        } else {
            let max_static_sq = (static_friction * max_friction_push_out).powi(2);
            let net_sq = clamped_net_u * clamped_net_u + clamped_net_v * clamped_net_v;
            if net_sq > max_static_sq {
                let max_dyn = dynamic_friction * max_friction_push_out;
                let multiplier = max_dyn / net_sq.sqrt();
                clamped_net_u *= multiplier;
                clamped_net_v *= multiplier;
                clamped_push_u = clamped_net_u - *net_u;
                clamped_push_v = clamped_net_v - *net_v;
                ratio = multiplier;
            }
        }
        *push_u = clamped_push_u;
        *push_v = clamped_push_v;
        *net_u = clamped_net_u;
        *net_v = clamped_net_v;
        ratio
    }

    /// Apply bilateral tangential position correction clamped by the Coulomb friction cone.
    fn apply_position_correction_tangential(
        &mut self,
        idx: usize,
        friction_stiffness: f64,
        max_friction_push_out: f64,
        du: f64,
        dv: f64,
    ) {
        let (push_u, push_v, tu, tv, u_ang0, v_ang0, u_ang1, v_ang1) = {
            let mp = &mut self.manifold_points[idx];
            let mut pu = -friction_stiffness * mp.contact_mass_tangent_u * du;
            let mut pv = -friction_stiffness * mp.contact_mass_tangent_v * dv;
            mp.static_friction_ratio = Self::clamp_friction_cone(
                self.static_friction,
                self.dynamic_friction,
                max_friction_push_out,
                &mut pu,
                &mut pv,
                &mut mp.net_push_out_tangent_u,
                &mut mp.net_push_out_tangent_v,
            );
            (
                pu,
                pv,
                mp.contact_tangent_u,
                mp.contact_tangent_v,
                mp.contact_tangent_u_angular_0,
                mp.contact_tangent_v_angular_0,
                mp.contact_tangent_u_angular_1,
                mp.contact_tangent_v_angular_1,
            )
        };

        let push = add(scale(tu, push_u), scale(tv, push_v));
        if self.is_dynamic(0) {
            self.bodies[0].apply_position_delta(scale(push, self.inv_ms[0]));
            self.bodies[0].apply_rotation_delta(add(scale(u_ang0, push_u), scale(v_ang0, push_v)));
        }
        if self.is_dynamic(1) {
            self.bodies[1].apply_position_delta(scale(push, -self.inv_ms[1]));
            self.bodies[1]
                .apply_rotation_delta(add(scale(u_ang1, -push_u), scale(v_ang1, -push_v)));
        }
    }

    /// Apply coupled normal + dynamic-friction velocity impulses for one manifold point.
    #[allow(clippy::too_many_arguments)]
    fn apply_velocity_correction(
        &mut self,
        idx: usize,
        dt: f64,
        dynamic_friction: f64,
        vn: f64,
        vu: f64,
        vv: f64,
        min_impulse_n: f64,
    ) {
        let (imp_n, imp_u, imp_v, imp_vec, n_ang0, u_ang0, v_ang0, n_ang1, u_ang1, v_ang1) = {
            let mp = &mut self.manifold_points[idx];
            let mut imp_n = -self.stiffness * mp.contact_mass_normal * vn;
            if mp.net_impulse_normal + imp_n < min_impulse_n {
                imp_n = min_impulse_n - mp.net_impulse_normal;
            }
            mp.net_impulse_normal += imp_n;

            let mut imp_vec = scale(mp.contact_normal, imp_n);
            let mut imp_u = 0.0;
            let mut imp_v = 0.0;

            if dynamic_friction > 0.0 && dt > 0.0 {
                let friction_stiff =
                    self.stiffness * self.settings.velocity_static_friction_stiffness;
                imp_u = -friction_stiff * mp.contact_mass_tangent_u * vu;
                imp_v = -friction_stiff * mp.contact_mass_tangent_v * vv;

                let total_imp_n = mp.net_impulse_normal
                    + (mp.net_soft_push_out_normal + mp.net_push_out_normal_with_momentum()) / dt;
                let min_max_friction_imp = self.min_max_friction_pushout / dt;
                let max_imp_t = dynamic_friction * min_max_friction_imp.max(total_imp_n);
                let max_imp_t_sq = max_imp_t * max_imp_t;
                let net_u = mp.net_impulse_tangent_u + mp.net_push_out_tangent_u / dt;
                let net_v = mp.net_impulse_tangent_v + mp.net_push_out_tangent_v / dt;
                let cand_u = net_u + imp_u;
                let cand_v = net_v + imp_v;
                let net_t_sq = cand_u * cand_u + cand_v * cand_v;

                if self.settings.skip_friction_at_zero_normal_impulse && max_imp_t <= 0.0 {
                    imp_u = 0.0;
                    imp_v = 0.0;
                } else if net_t_sq > max_imp_t_sq + SMALL_NUMBER {
                    let t_scale = max_imp_t / net_t_sq.sqrt();
                    imp_u = cand_u * t_scale - net_u;
                    imp_v = cand_v * t_scale - net_v;
                    mp.static_friction_ratio = t_scale;
                } else {
                    mp.static_friction_ratio = 1.0;
                }

                mp.net_impulse_tangent_u += imp_u;
                mp.net_impulse_tangent_v += imp_v;
                imp_vec = add(
                    imp_vec,
                    add(
                        scale(mp.contact_tangent_u, imp_u),
                        scale(mp.contact_tangent_v, imp_v),
                    ),
                );
            }

            (
                imp_n,
                imp_u,
                imp_v,
                imp_vec,
                mp.contact_normal_angular_0,
                mp.contact_tangent_u_angular_0,
                mp.contact_tangent_v_angular_0,
                mp.contact_normal_angular_1,
                mp.contact_tangent_u_angular_1,
                mp.contact_tangent_v_angular_1,
            )
        };

        if self.is_dynamic(0) {
            let dv0 = scale(imp_vec, self.inv_ms[0]);
            let dw0 = add(
                scale(n_ang0, imp_n),
                add(scale(u_ang0, imp_u), scale(v_ang0, imp_v)),
            );
            self.bodies[0].apply_velocity_delta(dv0, dw0);
        }
        if self.is_dynamic(1) {
            let dv1 = scale(imp_vec, -self.inv_ms[1]);
            let dw1 = add(
                scale(n_ang1, -imp_n),
                add(scale(u_ang1, -imp_u), scale(v_ang1, -imp_v)),
            );
            self.bodies[1].apply_velocity_delta(dv1, dw1);
        }
    }

    /// Apply a normal-only velocity impulse to one manifold point.
    fn apply_velocity_correction_normal(&mut self, idx: usize, vn: f64, min_impulse_n: f64) {
        let (imp_n, normal, n_ang0, n_ang1) = {
            let mp = &mut self.manifold_points[idx];
            let mut imp_n = -(self.stiffness * mp.contact_mass_normal) * vn;
            if mp.net_impulse_normal + imp_n < min_impulse_n {
                imp_n = min_impulse_n - mp.net_impulse_normal;
            }
            mp.net_impulse_normal += imp_n;
            (
                imp_n,
                mp.contact_normal,
                mp.contact_normal_angular_0,
                mp.contact_normal_angular_1,
            )
        };

        let imp = scale(normal, imp_n);
        if self.is_dynamic(0) {
            self.bodies[0].apply_velocity_delta(scale(imp, self.inv_ms[0]), scale(n_ang0, imp_n));
        }
        if self.is_dynamic(1) {
            self.bodies[1].apply_velocity_delta(scale(imp, -self.inv_ms[1]), scale(n_ang1, -imp_n));
        }
    }

    /// Solve restitution at the centroid of active manifold points to eliminate bounce torque jitter.
    fn solve_velocity_average(&mut self, dt: f64) {
        let (inv_m0, inv_i0, inv_m1, inv_i1) = self.dynamic_mass_properties();
        let mut r0_sum = [0.0; 3];
        let mut r1_sum = [0.0; 3];
        let mut target_vel_sum = 0.0;
        let mut push_out_sum = 0.0;
        let mut world_normal = [0.0; 3];
        let mut active_count = 0usize;

        for mp in &self.manifold_points {
            if self.should_solve_velocity(mp) {
                r0_sum = add(r0_sum, mp.relative_contact_points[0]);
                r1_sum = add(r1_sum, mp.relative_contact_points[1]);
                world_normal = mp.contact_normal;
                target_vel_sum += mp.contact_target_velocity_normal;
                push_out_sum += mp.net_push_out_normal_with_momentum();
                active_count += 1;
            }
        }
        if active_count <= 1 {
            return;
        }
        let inv_count = 1.0 / (active_count as f64);
        let r0_avg = scale(r0_sum, inv_count);
        let r1_avg = scale(r1_sum, inv_count);
        let target_vel_avg = target_vel_sum * inv_count;

        let r0_x_n = cross(r0_avg, world_normal);
        let r1_x_n = cross(r1_avg, world_normal);
        let mut inv_mass_n = 0.0;
        let mut ang0 = [0.0; 3];
        let mut ang1 = [0.0; 3];
        if self.is_dynamic(0) {
            ang0 = mat3_mul_vec(inv_i0, r0_x_n);
            inv_mass_n += dot(r0_x_n, ang0) + inv_m0;
        }
        if self.is_dynamic(1) {
            ang1 = mat3_mul_vec(inv_i1, r1_x_n);
            inv_mass_n += dot(r1_x_n, ang1) + inv_m1;
        }
        let mass_n = if inv_mass_n > SMALL_NUMBER {
            1.0 / inv_mass_n
        } else {
            0.0
        };

        let b0 = &self.bodies[0];
        let b1 = &self.bodies[1];
        let vn = -target_vel_avg + dot(sub(b0.v, b1.v), world_normal) + dot(b0.w, r0_x_n)
            - dot(b1.w, r1_x_n);
        let min_impulse_n = if dt > 0.0 {
            (-push_out_sum / dt).min(0.0)
        } else {
            0.0
        };
        let mut imp_n = -(self.stiffness * mass_n) * vn;
        if imp_n < min_impulse_n {
            imp_n = min_impulse_n;
        }

        let imp = scale(world_normal, imp_n);
        if self.is_dynamic(0) {
            self.bodies[0].apply_velocity_delta(scale(imp, inv_m0), scale(ang0, imp_n));
        }
        if self.is_dynamic(1) {
            self.bodies[1].apply_velocity_delta(scale(imp, -inv_m1), scale(ang1, -imp_n));
        }

        let distributed = imp_n * inv_count;
        for mp in &mut self.manifold_points {
            if mp.net_push_out_normal_with_momentum() > 0.0
                || mp.net_soft_push_out_normal > 0.0
                || mp.contact_delta_normal < self.soft_phi
            {
                mp.net_impulse_normal += distributed;
            }
        }
    }
}
