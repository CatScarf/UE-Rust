use crate::rig_vm_math_library as math_lib;
use ue_core::transform::FQuat;

/// Exponential smoothing factor matching UE 6 FMath::ExponentialSmoothingApprox.
fn exp_smooth_alpha(delta_time: f32, smoothing_time: f32) -> f32 {
    if smoothing_time <= 1.0e-4 {
        1.0
    } else {
        let a = delta_time / smoothing_time;
        1.0 - (-a).exp()
    }
}

/// Critically damped spring update matching UE 6 SpringMath::CriticalSpringDamper.
fn critical_spring_step(
    value: &mut f64,
    velocity: &mut f64,
    target: f64,
    smoothing_time: f64,
    delta_time: f64,
) {
    if smoothing_time <= 1.0e-4 || delta_time <= 0.0 {
        *value = target;
        *velocity = 0.0;
        return;
    }
    let omega = 2.0 / smoothing_time;
    let x = omega * delta_time;
    let exp_term = 1.0 / (1.0 + x + 0.48 * x * x + 0.235 * x * x * x);
    let change = *value - target;
    let temp = (*velocity + omega * change) * delta_time;
    *velocity = (*velocity - omega * temp) * exp_term;
    *value = target + (change + temp) * exp_term;
}

/// Exponentially damped float matching UE 6 FRigVMFunction_DampFloat.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionDampFloat {
    pub value: f32,
    pub target: f32,
    pub smoothing_time: f32,
    pub result: f32,
}

impl FRigVMFunctionDampFloat {
    /// Smoothly damp Value toward Target using SmoothingTime.
    pub fn execute(&mut self, delta_time: f32) {
        let alpha = exp_smooth_alpha(delta_time, self.smoothing_time);
        self.result = self.value + (self.target - self.value) * alpha;
    }
}

/// Exponentially damped 3D vector matching UE 6 FRigVMFunction_DampVector.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionDampVector {
    pub value: [f64; 3],
    pub target: [f64; 3],
    pub smoothing_time: f32,
    pub result: [f64; 3],
}

impl FRigVMFunctionDampVector {
    /// Smoothly damp vector Value toward Target using SmoothingTime.
    pub fn execute(&mut self, delta_time: f32) {
        let alpha = f64::from(exp_smooth_alpha(delta_time, self.smoothing_time));
        self.result = math_lib::vec3_lerp(self.value, self.target, alpha);
    }
}

/// Exponentially damped quaternion matching UE 6 FRigVMFunction_DampQuaternion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionDampQuaternion {
    pub value: FQuat,
    pub target: FQuat,
    pub smoothing_time: f32,
    pub result: FQuat,
}

impl Default for FRigVMFunctionDampQuaternion {
    /// Construct with identity quaternions.
    fn default() -> Self {
        let id = FQuat([0.0, 0.0, 0.0, 1.0]);
        Self {
            value: id,
            target: id,
            smoothing_time: 0.0,
            result: id,
        }
    }
}

impl FRigVMFunctionDampQuaternion {
    /// Smoothly damp quaternion Value toward Target via shortest-arc Slerp.
    pub fn execute(&mut self, delta_time: f32) {
        let alpha = f64::from(exp_smooth_alpha(delta_time, self.smoothing_time));
        self.result = math_lib::quat_slerp(self.value, self.target, alpha);
    }
}

/// Critically damped float spring matching UE 6 FRigVMFunction_SpringDampFloat.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionSpringDampFloat {
    pub value: f32,
    pub value_velocity: f32,
    pub target: f32,
    pub smoothing_time: f32,
}

impl FRigVMFunctionSpringDampFloat {
    /// Advance float spring value and velocity toward Target.
    pub fn execute(&mut self, delta_time: f32) {
        let mut v = f64::from(self.value);
        let mut vel = f64::from(self.value_velocity);
        critical_spring_step(
            &mut v,
            &mut vel,
            f64::from(self.target),
            f64::from(self.smoothing_time),
            f64::from(delta_time),
        );
        self.value = v as f32;
        self.value_velocity = vel as f32;
    }
}

/// Critically damped vector spring matching UE 6 FRigVMFunction_SpringDampVector.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionSpringDampVector {
    pub value: [f64; 3],
    pub value_velocity: [f64; 3],
    pub target: [f64; 3],
    pub smoothing_time: f32,
}

impl FRigVMFunctionSpringDampVector {
    /// Advance 3D vector spring position and velocity toward Target.
    pub fn execute(&mut self, delta_time: f32) {
        let smooth = f64::from(self.smoothing_time);
        let dt = f64::from(delta_time);
        for i in 0..3 {
            critical_spring_step(
                &mut self.value[i],
                &mut self.value_velocity[i],
                self.target[i],
                smooth,
                dt,
            );
        }
    }
}

/// Critically damped quaternion spring matching UE 6 FRigVMFunction_SpringDampQuat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FRigVMFunctionSpringDampQuat {
    pub value: FQuat,
    pub value_velocity: [f64; 3],
    pub target: FQuat,
    pub smoothing_time: f32,
}

impl Default for FRigVMFunctionSpringDampQuat {
    /// Construct with identity quaternions and zero angular velocity.
    fn default() -> Self {
        let id = FQuat([0.0, 0.0, 0.0, 1.0]);
        Self {
            value: id,
            value_velocity: [0.0; 3],
            target: id,
            smoothing_time: 0.0,
        }
    }
}

impl FRigVMFunctionSpringDampQuat {
    /// Advance quaternion spring orientation and angular velocity toward Target.
    pub fn execute(&mut self, delta_time: f32) {
        let dt = f64::from(delta_time);
        let smooth = f64::from(self.smoothing_time);
        if smooth <= 1.0e-4 || dt <= 0.0 {
            self.value = math_lib::quat_normalize(self.target);
            self.value_velocity = [0.0; 3];
            return;
        }
        let delta_q = math_lib::quat_normalize(math_lib::quat_mul(
            self.value,
            math_lib::quat_inverse(self.target),
        ));
        let mut rot_vec = quat_to_rotation_vector(delta_q);
        for i in 0..3 {
            critical_spring_step(
                &mut rot_vec[i],
                &mut self.value_velocity[i],
                0.0,
                smooth,
                dt,
            );
        }
        let step_q = quat_from_rotation_vector(rot_vec);
        self.value = math_lib::quat_normalize(math_lib::quat_mul(step_q, self.target));
    }
}

/// Convert a unit quaternion into its shortest-arc axis-angle rotation vector (radians).
fn quat_to_rotation_vector(q: FQuat) -> [f64; 3] {
    let [mut x, mut y, mut z, mut w] = math_lib::quat_normalize(q).0;
    if w < 0.0 {
        x = -x;
        y = -y;
        z = -z;
        w = -w;
    }
    let sin_half = (x * x + y * y + z * z).sqrt();
    if sin_half <= 1.0e-8 {
        return [0.0; 3];
    }
    let angle = 2.0 * sin_half.atan2(w);
    let scale = angle / sin_half;
    [x * scale, y * scale, z * scale]
}

/// Exponentiate an axis-angle rotation vector (radians) into a unit quaternion.
fn quat_from_rotation_vector(v: [f64; 3]) -> FQuat {
    let angle = math_lib::vec3_len(v);
    if angle <= 1.0e-8 {
        return FQuat([0.0, 0.0, 0.0, 1.0]);
    }
    math_lib::quat_from_axis_angle(math_lib::vec3_scale(v, 1.0 / angle), angle)
}
