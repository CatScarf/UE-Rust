//! Constraint solver body state matching UE 6 `Chaos::FSolverBody` and `FConstraintSolverBody`.

use ue_core::transform::FVector;

use crate::particle_handle::FPBDRigidParticle;

const SMALL_NUMBER: f64 = 1e-8;
const ZERO_MASS_THRESHOLD: f64 = 1e-12;

/// Add two 3D vectors component-wise.
fn add(a: FVector, b: FVector) -> FVector {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Scale a 3D vector by a scalar.
fn scale(v: FVector, s: f64) -> FVector {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// Solver-local rigid body state matching UE 6 `FConstraintSolverBody`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FConstraintSolverBody {
    pub inv_m: f64,
    pub inv_i: [[f64; 3]; 3],
    pub inv_m_scale: f64,
    pub dp: FVector,
    pub dq: FVector,
    pub cp: FVector,
    pub cq: FVector,
    pub v: FVector,
    pub w: FVector,
}

impl FConstraintSolverBody {
    /// Create a static or immovable solver body with zero inverse mass.
    pub fn static_body() -> Self {
        Self {
            inv_m: 0.0,
            inv_i: [[0.0; 3]; 3],
            inv_m_scale: 1.0,
            ..Self::default()
        }
    }

    /// Create a dynamic solver body with explicit inverse mass, world inverse inertia, and velocities.
    pub fn dynamic_body(inv_m: f64, inv_i: [[f64; 3]; 3], v: FVector, w: FVector) -> Self {
        Self {
            inv_m: inv_m.max(0.0),
            inv_i,
            inv_m_scale: 1.0,
            dp: [0.0; 3],
            dq: [0.0; 3],
            cp: [0.0; 3],
            cq: [0.0; 3],
            v,
            w,
        }
    }

    /// Gather solver state from an existing rigid particle handle.
    pub fn from_particle(particle: &FPBDRigidParticle) -> Self {
        if !particle.is_dynamic() || particle.sleeping {
            return Self::static_body();
        }
        Self::dynamic_body(
            particle.inverse_mass,
            particle.world_inverse_inertia(),
            particle.linear_velocity,
            particle.angular_velocity,
        )
    }

    /// Write solved position and velocity deltas back into a rigid particle.
    pub fn scatter_to_particle(&self, particle: &mut FPBDRigidParticle) -> Result<(), String> {
        if !self.is_dynamic() || !particle.is_dynamic() {
            return Ok(());
        }
        let total_dp = add(self.dp, self.cp);
        particle.position = add(particle.position, total_dp);
        particle.linear_velocity = self.v;
        particle.angular_velocity = self.w;
        particle.update_bounds()
    }

    /// Return whether this solver body has non-zero dynamic inverse mass.
    pub fn is_dynamic(&self) -> bool {
        self.effective_inv_m() > ZERO_MASS_THRESHOLD
    }

    /// Return shock-propagation-scaled inverse mass.
    pub fn effective_inv_m(&self) -> f64 {
        self.inv_m * self.inv_m_scale
    }

    /// Return shock-propagation-scaled world inverse inertia tensor.
    pub fn effective_inv_i(&self) -> [[f64; 3]; 3] {
        let s = self.inv_m_scale;
        [
            [
                self.inv_i[0][0] * s,
                self.inv_i[0][1] * s,
                self.inv_i[0][2] * s,
            ],
            [
                self.inv_i[1][0] * s,
                self.inv_i[1][1] * s,
                self.inv_i[1][2] * s,
            ],
            [
                self.inv_i[2][0] * s,
                self.inv_i[2][1] * s,
                self.inv_i[2][2] * s,
            ],
        ]
    }

    /// Accumulate a momentum-carrying positional delta.
    pub fn apply_position_delta(&mut self, dx: FVector) {
        self.dp = add(self.dp, dx);
    }

    /// Accumulate a momentum-carrying infinitesimal angular delta.
    pub fn apply_rotation_delta(&mut self, dr: FVector) {
        self.dq = add(self.dq, dr);
    }

    /// Accumulate a split-impulse positional correction that does not alter implicit velocity.
    pub fn apply_position_correction_delta(&mut self, dx: FVector) {
        self.cp = add(self.cp, dx);
    }

    /// Accumulate a split-impulse angular correction that does not alter implicit velocity.
    pub fn apply_rotation_correction_delta(&mut self, dr: FVector) {
        self.cq = add(self.cq, dr);
    }

    /// Accumulate linear and angular velocity deltas.
    pub fn apply_velocity_delta(&mut self, dv: FVector, dw: FVector) {
        self.v = add(self.v, dv);
        self.w = add(self.w, dw);
    }

    /// Derive implicit post-position-solve velocity update `v += dp / dt`, `w += dq / dt`.
    pub fn update_implicit_velocity(&mut self, dt: f64) {
        if self.is_dynamic() && dt > SMALL_NUMBER {
            let inv_dt = 1.0 / dt;
            self.v = add(self.v, scale(self.dp, inv_dt));
            self.w = add(self.w, scale(self.dq, inv_dt));
        }
    }
}
