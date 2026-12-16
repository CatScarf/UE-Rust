use crate::rig_unit::FRigUnit;
use crate::rig_unit_context::FControlRigExecuteContext;
use std::f32::consts::PI;
use ue_core::transform::FQuat;

const FIXED_TIME_STEP: f32 = 1.0 / 60.0;
const MAX_TIME_STEP: f32 = 0.1;

/// Persistent scalar spring integrator state matching UE 6 FFloatSpringState.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FFloatSpringState {
    pub prev_error: f32,
    pub velocity: f32,
    pub initialized: bool,
}

/// Persistent 3D vector spring integrator state matching UE 6 FVectorSpringState.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FVectorSpringState {
    pub prev_error: [f64; 3],
    pub velocity: [f64; 3],
    pub initialized: bool,
}

/// Persistent quaternion spring integrator state matching UE 6 FQuaternionSpringState.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FQuaternionSpringState {
    pub angular_velocity: [f64; 3],
    pub initialized: bool,
}

/// Integrate a damped harmonic scalar spring step matching UE 6 UKismetMathLibrary::FloatSpringInterp.
#[allow(clippy::too_many_arguments)]
pub fn float_spring_interp(
    current: f32,
    target: f32,
    state: &mut FFloatSpringState,
    stiffness: f32,
    critical_damping_factor: f32,
    delta_time: f32,
    mass: f32,
    initialize_from_target: bool,
) -> f32 {
    if delta_time <= 1.0e-6 {
        return current;
    }
    if !state.initialized {
        state.initialized = true;
        state.velocity = 0.0;
        if initialize_from_target {
            state.prev_error = 0.0;
            return target;
        }
    }
    let m = mass.max(1.0e-5);
    let omega = (stiffness / m).max(0.0).sqrt();
    let damping = 2.0 * critical_damping_factor.max(0.0) * omega;
    let error = current - target;
    let accel = -(stiffness / m) * error - damping * state.velocity;
    state.velocity += accel * delta_time;
    state.prev_error = error;
    current + state.velocity * delta_time
}

/// Integrate a damped harmonic 3D vector spring step matching UE 6 UKismetMathLibrary::VectorSpringInterp.
#[allow(clippy::too_many_arguments)]
pub fn vector_spring_interp(
    current: [f64; 3],
    target: [f64; 3],
    state: &mut FVectorSpringState,
    stiffness: f32,
    critical_damping_factor: f32,
    delta_time: f32,
    mass: f32,
    initialize_from_target: bool,
) -> [f64; 3] {
    if delta_time <= 1.0e-6 {
        return current;
    }
    if !state.initialized {
        state.initialized = true;
        state.velocity = [0.0; 3];
        if initialize_from_target {
            state.prev_error = [0.0; 3];
            return target;
        }
    }
    let dt = f64::from(delta_time);
    let m = f64::from(mass.max(1.0e-5));
    let k = f64::from(stiffness.max(0.0));
    let omega = (k / m).sqrt();
    let damping = 2.0 * f64::from(critical_damping_factor.max(0.0)) * omega;
    let mut out = current;
    for i in 0..3 {
        let error = current[i] - target[i];
        let accel = -(k / m) * error - damping * state.velocity[i];
        state.velocity[i] += accel * dt;
        state.prev_error[i] = error;
        out[i] = current[i] + state.velocity[i] * dt;
    }
    out
}

/// Legacy fixed-step float spring unit matching UE 6 FRigUnit_SpringInterp.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitSpringInterp {
    pub current: f32,
    pub target: f32,
    pub stiffness: f32,
    pub critical_damping: f32,
    pub mass: f32,
    pub result: f32,
    pub spring_state: FFloatSpringState,
}

impl Default for FRigUnitSpringInterp {
    /// Initialize with UE 6 default stiffness `10.0`, critical damping `2.0`, mass `10.0`.
    fn default() -> Self {
        Self {
            current: 0.0,
            target: 0.0,
            stiffness: 10.0,
            critical_damping: 2.0,
            mass: 10.0,
            result: 0.0,
            spring_state: FFloatSpringState::default(),
        }
    }
}

impl FRigUnit for FRigUnitSpringInterp {
    /// Sub-step float spring interpolation at 60 Hz capped to MAX_TIME_STEP.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let mut remaining = context.delta_time.min(MAX_TIME_STEP);
        self.result = self.current;
        while remaining >= FIXED_TIME_STEP {
            self.result = float_spring_interp(
                self.result,
                self.target,
                &mut self.spring_state,
                self.stiffness,
                self.critical_damping,
                FIXED_TIME_STEP,
                self.mass,
                false,
            );
            remaining -= FIXED_TIME_STEP;
        }
        self.result = float_spring_interp(
            self.result,
            self.target,
            &mut self.spring_state,
            self.stiffness,
            self.critical_damping,
            remaining,
            self.mass,
            false,
        );
    }
}

/// Frequency-parameterized float spring unit matching UE 6 FRigUnit_SpringInterpV2.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitSpringInterpV2 {
    pub target: f32,
    pub strength: f32,
    pub critical_damping: f32,
    pub force: f32,
    pub use_current_input: bool,
    pub current: f32,
    pub target_velocity_amount: f32,
    pub initialize_from_target: bool,
    pub result: f32,
    pub velocity: f32,
    pub simulated_result: f32,
    pub spring_state: FFloatSpringState,
}

impl Default for FRigUnitSpringInterpV2 {
    /// Initialize with UE 6 default frequency `4.0 Hz` and critical damping `1.0`.
    fn default() -> Self {
        Self {
            target: 0.0,
            strength: 4.0,
            critical_damping: 1.0,
            force: 0.0,
            use_current_input: false,
            current: 0.0,
            target_velocity_amount: 0.0,
            initialize_from_target: false,
            result: 0.0,
            velocity: 0.0,
            simulated_result: 0.0,
            spring_state: FFloatSpringState::default(),
        }
    }
}

impl FRigUnit for FRigUnitSpringInterpV2 {
    /// Step float spring using UE 6's `omega = Strength * 2*PI`, `Stiffness = omega^2` formulation.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let angular_freq = self.strength * 2.0 * PI;
        let stiffness = angular_freq * angular_freq;
        let mut adjusted_target = self.target;
        if stiffness.abs() > 1.0e-6 {
            adjusted_target += self.force / stiffness;
        } else {
            self.spring_state.velocity += self.force * context.delta_time;
        }
        let start = if self.use_current_input {
            self.current
        } else {
            self.simulated_result
        };
        let init_from_target = !self.use_current_input || self.initialize_from_target;
        self.simulated_result = float_spring_interp(
            start,
            adjusted_target,
            &mut self.spring_state,
            stiffness,
            self.critical_damping,
            context.delta_time,
            1.0,
            init_from_target,
        );
        self.result = self.simulated_result;
        self.velocity = self.spring_state.velocity;
    }
}

/// Frequency-parameterized 3D vector spring unit matching UE 6 FRigUnit_SpringInterpVectorV2.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitSpringInterpVectorV2 {
    pub target: [f64; 3],
    pub strength: f32,
    pub critical_damping: f32,
    pub force: [f64; 3],
    pub use_current_input: bool,
    pub current: [f64; 3],
    pub initialize_from_target: bool,
    pub result: [f64; 3],
    pub velocity: [f64; 3],
    pub simulated_result: [f64; 3],
    pub spring_state: FVectorSpringState,
}

impl Default for FRigUnitSpringInterpVectorV2 {
    /// Initialize with UE 6 default frequency `4.0 Hz` and critical damping `1.0`.
    fn default() -> Self {
        Self {
            target: [0.0; 3],
            strength: 4.0,
            critical_damping: 1.0,
            force: [0.0; 3],
            use_current_input: false,
            current: [0.0; 3],
            initialize_from_target: false,
            result: [0.0; 3],
            velocity: [0.0; 3],
            simulated_result: [0.0; 3],
            spring_state: FVectorSpringState::default(),
        }
    }
}

impl FRigUnit for FRigUnitSpringInterpVectorV2 {
    /// Step 3D vector spring using UE 6's `omega = Strength * 2*PI`, `Stiffness = omega^2` formulation.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let angular_freq = self.strength * 2.0 * PI;
        let stiffness = angular_freq * angular_freq;
        let mut adjusted_target = self.target;
        if stiffness.abs() > 1.0e-6 {
            let inv_k = 1.0 / f64::from(stiffness);
            for i in 0..3 {
                adjusted_target[i] += self.force[i] * inv_k;
            }
        } else {
            let dt = f64::from(context.delta_time);
            for i in 0..3 {
                self.spring_state.velocity[i] += self.force[i] * dt;
            }
        }
        let start = if self.use_current_input {
            self.current
        } else {
            self.simulated_result
        };
        let init_from_target = !self.use_current_input || self.initialize_from_target;
        self.simulated_result = vector_spring_interp(
            start,
            adjusted_target,
            &mut self.spring_state,
            stiffness,
            self.critical_damping,
            context.delta_time,
            1.0,
            init_from_target,
        );
        self.result = self.simulated_result;
        self.velocity = self.spring_state.velocity;
    }
}

/// Frequency-parameterized quaternion spring unit matching UE 6 FRigUnit_SpringInterpQuaternionV2.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigUnitSpringInterpQuaternionV2 {
    pub target: FQuat,
    pub strength: f32,
    pub critical_damping: f32,
    pub torque: [f64; 3],
    pub use_current_input: bool,
    pub current: FQuat,
    pub initialize_from_target: bool,
    pub result: FQuat,
    pub angular_velocity: [f64; 3],
    pub simulated_result: FQuat,
    pub spring_state: FQuaternionSpringState,
}

impl Default for FRigUnitSpringInterpQuaternionV2 {
    /// Initialize with identity quaternions and UE 6 default frequency `4.0 Hz`.
    fn default() -> Self {
        let id = FQuat([0.0, 0.0, 0.0, 1.0]);
        Self {
            target: id,
            strength: 4.0,
            critical_damping: 1.0,
            torque: [0.0; 3],
            use_current_input: false,
            current: id,
            initialize_from_target: false,
            result: id,
            angular_velocity: [0.0; 3],
            simulated_result: id,
            spring_state: FQuaternionSpringState::default(),
        }
    }
}

impl FRigUnit for FRigUnitSpringInterpQuaternionV2 {
    /// Advance quaternion spring toward `target` with external `torque`.
    fn execute(&mut self, context: &mut FControlRigExecuteContext) {
        let dt = f64::from(context.delta_time);
        if dt <= 1.0e-6 {
            return;
        }
        let angular_freq = f64::from(self.strength * 2.0 * PI);
        let stiffness = angular_freq * angular_freq;
        let damping = 2.0 * f64::from(self.critical_damping.max(0.0)) * angular_freq;
        for i in 0..3 {
            self.spring_state.angular_velocity[i] += self.torque[i] * dt;
        }
        let start = if self.use_current_input {
            self.current
        } else {
            self.simulated_result
        };
        if !self.spring_state.initialized {
            self.spring_state.initialized = true;
            if !self.use_current_input || self.initialize_from_target {
                self.simulated_result = self.target;
                self.result = self.target;
                return;
            }
        }
        let dot = start.0[0] * self.target.0[0]
            + start.0[1] * self.target.0[1]
            + start.0[2] * self.target.0[2]
            + start.0[3] * self.target.0[3];
        let sign = if dot < 0.0 { -1.0 } else { 1.0 };
        let t = [
            self.target.0[0] * sign,
            self.target.0[1] * sign,
            self.target.0[2] * sign,
            self.target.0[3] * sign,
        ];
        let err = [
            2.0 * (start.0[3] * t[0] - start.0[0] * t[3] - start.0[1] * t[2] + start.0[2] * t[1]),
            2.0 * (start.0[3] * t[1] + start.0[0] * t[2] - start.0[1] * t[3] - start.0[2] * t[0]),
            2.0 * (start.0[3] * t[2] - start.0[0] * t[1] + start.0[1] * t[0] - start.0[2] * t[3]),
        ];
        for i in 0..3 {
            let accel = stiffness * err[i] - damping * self.spring_state.angular_velocity[i];
            self.spring_state.angular_velocity[i] += accel * dt;
        }
        let w = self.spring_state.angular_velocity;
        let half_dt = 0.5 * dt;
        let q = start.0;
        let mut next = [
            q[0] + half_dt * (w[0] * q[3] + w[1] * q[2] - w[2] * q[1]),
            q[1] + half_dt * (w[1] * q[3] + w[2] * q[0] - w[0] * q[2]),
            q[2] + half_dt * (w[2] * q[3] + w[0] * q[1] - w[1] * q[0]),
            q[3] + half_dt * (-w[0] * q[0] - w[1] * q[1] - w[2] * q[2]),
        ];
        let len =
            (next[0] * next[0] + next[1] * next[1] + next[2] * next[2] + next[3] * next[3]).sqrt();
        if len > 1.0e-8 {
            for c in &mut next {
                *c /= len;
            }
        }
        self.simulated_result = FQuat(next);
        self.result = self.simulated_result;
        self.angular_velocity = self.spring_state.angular_velocity;
    }
}
