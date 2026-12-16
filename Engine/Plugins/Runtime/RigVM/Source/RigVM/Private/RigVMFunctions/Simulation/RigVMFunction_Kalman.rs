use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

/// Largest BufferSize supported by Kalman units matching UE::RigVM::MaximumKalmanBufferSize.
pub const MAXIMUM_KALMAN_BUFFER_SIZE: i32 = 512;

/// Validate Kalman buffer size in [1, 512], emitting a warning once when requested.
fn is_supported_kalman_buffer_size(
    buffer_size: i32,
    report: bool,
    log: Option<&mut FRigVMLog>,
) -> bool {
    if buffer_size > 0 && buffer_size <= MAXIMUM_KALMAN_BUFFER_SIZE {
        return true;
    }
    if report && let Some(vm_log) = log {
        vm_log.report(
            FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
            "Kalman",
            0,
            &format!(
                "BufferSize {buffer_size} is out of range. It must be between 1 and {MAXIMUM_KALMAN_BUFFER_SIZE}."
            ),
        );
    }
    false
}

/// Sliding-window float smoother matching UE 6 FRigVMFunction_KalmanFloat.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMFunctionKalmanFloat {
    pub value: f32,
    pub buffer_size: i32,
    pub result: f32,
    pub buffer: Vec<f32>,
    pub last_insert_index: i32,
}

impl Default for FRigVMFunctionKalmanFloat {
    /// Construct with UE 6 default BufferSize=16.
    fn default() -> Self {
        Self {
            value: 0.0,
            buffer_size: 16,
            result: 0.0,
            buffer: Vec::new(),
            last_insert_index: 0,
        }
    }
}

impl FRigVMFunctionKalmanFloat {
    /// Clear the internal ring buffer matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.buffer.clear();
    }

    /// Insert Value into the ring buffer and compute the arithmetic mean of valid entries.
    pub fn execute(&mut self, log: Option<&mut FRigVMLog>) {
        if !is_supported_kalman_buffer_size(self.buffer_size, self.buffer.is_empty(), log) {
            self.result = self.value;
            return;
        }
        let target_len = self.buffer_size as usize;
        if self.buffer.len() != target_len {
            self.buffer.resize(target_len, f32::MAX);
            self.buffer.fill(f32::MAX);
            self.last_insert_index = -1;
        }
        if self.last_insert_index == (self.buffer.len() as i32) - 1 {
            self.last_insert_index = -1;
        }
        self.last_insert_index += 1;
        self.buffer[self.last_insert_index as usize] = self.value;

        let mut sum = 0.0f32;
        let mut count = 0i32;
        for &v in &self.buffer {
            if v == f32::MAX {
                break;
            }
            sum += v;
            count += 1;
        }
        self.result = if count > 0 { sum / count as f32 } else { 0.0 };
    }
}

/// Sliding-window vector smoother matching UE 6 FRigVMFunction_KalmanVector.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMFunctionKalmanVector {
    pub value: [f64; 3],
    pub buffer_size: i32,
    pub result: [f64; 3],
    pub buffer: Vec<[f64; 3]>,
    pub last_insert_index: i32,
}

impl Default for FRigVMFunctionKalmanVector {
    /// Construct with UE 6 default BufferSize=16.
    fn default() -> Self {
        Self {
            value: [0.0; 3],
            buffer_size: 16,
            result: [0.0; 3],
            buffer: Vec::new(),
            last_insert_index: 0,
        }
    }
}

impl FRigVMFunctionKalmanVector {
    /// Clear the internal ring buffer matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.buffer.clear();
    }

    /// Insert Value into the ring buffer and average all populated vector entries.
    pub fn execute(&mut self, log: Option<&mut FRigVMLog>) {
        if !is_supported_kalman_buffer_size(self.buffer_size, self.buffer.is_empty(), log) {
            self.result = self.value;
            return;
        }
        let target_len = self.buffer_size as usize;
        if self.buffer.len() != target_len {
            self.buffer
                .resize(target_len, [f64::from(f32::MAX), 0.0, 0.0]);
            for slot in &mut self.buffer {
                slot[0] = f64::from(f32::MAX);
            }
            self.last_insert_index = -1;
        }
        if self.last_insert_index == (self.buffer.len() as i32) - 1 {
            self.last_insert_index = -1;
        }
        self.last_insert_index += 1;
        self.buffer[self.last_insert_index as usize] = self.value;

        let mut sum = [0.0f64; 3];
        let mut count = 0i32;
        for &v in &self.buffer {
            if v[0] == f64::from(f32::MAX) {
                break;
            }
            sum = math_lib::vec3_add(sum, v);
            count += 1;
        }
        self.result = if count > 0 {
            math_lib::vec3_scale(sum, 1.0 / f64::from(count))
        } else {
            [0.0; 3]
        };
    }
}

/// Sliding-window transform smoother matching UE 6 FRigVMFunction_KalmanTransform.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMFunctionKalmanTransform {
    pub value: FTransform,
    pub buffer_size: i32,
    pub result: FTransform,
    pub buffer: Vec<FTransform>,
    pub last_insert_index: i32,
}

impl Default for FRigVMFunctionKalmanTransform {
    /// Construct with identity transforms and UE 6 default BufferSize=16.
    fn default() -> Self {
        Self {
            value: FTransform::identity(),
            buffer_size: 16,
            result: FTransform::identity(),
            buffer: Vec::new(),
            last_insert_index: 0,
        }
    }
}

impl FRigVMFunctionKalmanTransform {
    /// Clear the internal ring buffer matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.buffer.clear();
    }

    /// Insert Value and average location, X/Y rotation basis axes, and scale matching UE 6.
    pub fn execute(&mut self, log: Option<&mut FRigVMLog>) {
        if !is_supported_kalman_buffer_size(self.buffer_size, self.buffer.is_empty(), log) {
            self.result = self.value;
            return;
        }
        let target_len = self.buffer_size as usize;
        if self.buffer.len() != target_len {
            let mut sentinel = FTransform::identity();
            sentinel.translation = [f64::from(f32::MAX); 3];
            self.buffer.resize(target_len, sentinel);
            for slot in &mut self.buffer {
                slot.translation = [f64::from(f32::MAX); 3];
            }
            self.last_insert_index = -1;
        }
        if self.last_insert_index == (self.buffer.len() as i32) - 1 {
            self.last_insert_index = -1;
        }
        self.last_insert_index += 1;
        self.buffer[self.last_insert_index as usize] = self.value;

        let mut location = [0.0f64; 3];
        let mut axis_x = [0.0f64; 3];
        let mut axis_y = [0.0f64; 3];
        let mut scale = [0.0f64; 3];
        let mut count = 0i32;
        for xform in &self.buffer {
            if xform.translation[0] == f64::from(f32::MAX) {
                break;
            }
            location = math_lib::vec3_add(location, xform.translation);
            axis_x = math_lib::vec3_add(
                axis_x,
                math_lib::quat_rotate_vector(xform.rotation, [1.0, 0.0, 0.0]),
            );
            axis_y = math_lib::vec3_add(
                axis_y,
                math_lib::quat_rotate_vector(xform.rotation, [0.0, 1.0, 0.0]),
            );
            scale = math_lib::vec3_add(scale, xform.scale);
            count += 1;
        }
        if count > 0 {
            let inv = 1.0 / f64::from(count);
            location = math_lib::vec3_scale(location, inv);
            axis_x = math_lib::vec3_safe_normal(math_lib::vec3_scale(axis_x, inv));
            axis_y = math_lib::vec3_safe_normal(math_lib::vec3_scale(axis_y, inv));
            scale = math_lib::vec3_scale(scale, inv);
        }
        self.result = FTransform {
            translation: location,
            rotation: math_lib::quat_from_xy(axis_x, axis_y),
            scale,
        };
    }
}
