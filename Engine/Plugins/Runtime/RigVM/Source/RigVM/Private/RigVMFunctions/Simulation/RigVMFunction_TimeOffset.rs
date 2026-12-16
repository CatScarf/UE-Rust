use crate::rig_vm_log::{ERigVMLogSeverity, FRigVMLog, FRigVMLogSettings};
use crate::rig_vm_math_library as math_lib;
use ue_core::transform::FTransform;

/// Small epsilon matching UE_SMALL_NUMBER (1e-8).
const UE_SMALL_NUMBER: f32 = 1.0e-8;

/// Validate TimeOffset BufferSize and TimeRange, warning once before initialization.
fn validate_time_offset_params(
    buffer_size: i32,
    time_range: f32,
    is_initialized: bool,
    log: Option<&mut FRigVMLog>,
) -> bool {
    if buffer_size <= 0 {
        if !is_initialized && let Some(vm_log) = log {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "TimeOffset",
                0,
                "BufferSize is too small.",
            );
        }
        return false;
    }
    if time_range <= 0.0 {
        if !is_initialized && let Some(vm_log) = log {
            vm_log.report(
                FRigVMLogSettings::new(ERigVMLogSeverity::Warning, false),
                "TimeOffset",
                0,
                "TimeRange is too small.",
            );
        }
        return false;
    }
    true
}

/// Find the two surrounding history sample indices and blend factor T for SecondsAgo.
fn find_time_offset_bracket(
    delta_times: &[f32],
    last_insert_index: i32,
    upper_bound: i32,
    seconds_ago: f32,
) -> (Option<usize>, usize, f32) {
    let mut index = last_insert_index;
    if seconds_ago < delta_times[index as usize] || upper_bound == 1 {
        let t = seconds_ago / delta_times[index as usize];
        return (None, index as usize, t);
    }
    let mut prev_a: Option<usize> = None;
    let mut cur_b = index as usize;
    let mut t = 0.0f32;
    let mut accumulated = 0.0f32;
    for _ in 0..upper_bound {
        cur_b = index as usize;
        if accumulated >= seconds_ago {
            t = 1.0 - (accumulated - seconds_ago) / delta_times[cur_b];
            break;
        }
        accumulated += delta_times[cur_b];
        prev_a = Some(cur_b);
        index = (index - 1 + upper_bound) % upper_bound;
    }
    (prev_a, cur_b, t)
}

/// Record a new sample into a TimeOffset ring buffer matching UE 6 cadence logic.
#[allow(clippy::too_many_arguments)]
fn push_time_offset_sample<T: Clone>(
    value: &T,
    buffer: &mut [T],
    delta_times: &mut [f32],
    last_insert_index: &mut i32,
    upper_bound: &mut i32,
    max_size: i32,
    time_range: f32,
    delta_time: f32,
) {
    if delta_time <= UE_SMALL_NUMBER {
        return;
    }
    if *upper_bound == 0 {
        *last_insert_index = 0;
        buffer[0] = value.clone();
        delta_times[0] = delta_time;
        *upper_bound = 1;
        return;
    }
    let seconds_per_entry = time_range / (max_size - 1) as f32;
    let last_idx = *last_insert_index as usize;
    if delta_times[last_idx] > (seconds_per_entry - delta_time * 0.5) {
        if *upper_bound < max_size {
            *last_insert_index = *upper_bound;
            buffer[*upper_bound as usize] = value.clone();
            delta_times[*upper_bound as usize] = delta_time;
            *upper_bound += 1;
        } else {
            *last_insert_index = (*last_insert_index + 1) % *upper_bound;
            let idx = *last_insert_index as usize;
            buffer[idx] = value.clone();
            delta_times[idx] = delta_time;
        }
    } else {
        delta_times[last_idx] += delta_time;
    }
}

/// Delayed float history sampler matching UE 6 FRigVMFunction_TimeOffsetFloat.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMFunctionTimeOffsetFloat {
    pub value: f32,
    pub seconds_ago: f32,
    pub buffer_size: i32,
    pub time_range: f32,
    pub result: f32,
    pub buffer: Vec<f32>,
    pub delta_times: Vec<f32>,
    pub last_insert_index: i32,
    pub upper_bound: i32,
}

impl Default for FRigVMFunctionTimeOffsetFloat {
    /// Construct with UE 6 defaults (SecondsAgo=0.5, BufferSize=16, TimeRange=5).
    fn default() -> Self {
        Self {
            value: 0.0,
            seconds_ago: 0.5,
            buffer_size: 16,
            time_range: 5.0,
            result: 0.0,
            buffer: Vec::new(),
            delta_times: Vec::new(),
            last_insert_index: 0,
            upper_bound: 0,
        }
    }
}

impl FRigVMFunctionTimeOffsetFloat {
    /// Reset history buffers matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.buffer.clear();
        self.delta_times.clear();
        self.upper_bound = 0;
        self.last_insert_index = 0;
    }

    /// Sample the buffered float value SecondsAgo and record the current Value.
    pub fn execute(&mut self, delta_time: f32, log: Option<&mut FRigVMLog>) {
        self.result = self.value;
        let is_init = !self.buffer.is_empty();
        if !validate_time_offset_params(self.buffer_size, self.time_range, is_init, log) {
            return;
        }
        if !is_init {
            self.upper_bound = 0;
        }
        let max_size = self.buffer_size.clamp(2, 512);
        self.buffer.resize(max_size as usize, 0.0);
        self.delta_times.resize(max_size as usize, 0.0);
        if self.upper_bound > 0 {
            let (a_idx, b_idx, t) = find_time_offset_bracket(
                &self.delta_times,
                self.last_insert_index,
                self.upper_bound,
                self.seconds_ago,
            );
            let a = a_idx.map_or(self.value, |i| self.buffer[i]);
            let b = self.buffer[b_idx];
            self.result = a + (b - a) * t;
        }
        push_time_offset_sample(
            &self.value,
            &mut self.buffer,
            &mut self.delta_times,
            &mut self.last_insert_index,
            &mut self.upper_bound,
            max_size,
            self.time_range,
            delta_time,
        );
    }
}

/// Delayed vector history sampler matching UE 6 FRigVMFunction_TimeOffsetVector.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMFunctionTimeOffsetVector {
    pub value: [f64; 3],
    pub seconds_ago: f32,
    pub buffer_size: i32,
    pub time_range: f32,
    pub result: [f64; 3],
    pub buffer: Vec<[f64; 3]>,
    pub delta_times: Vec<f32>,
    pub last_insert_index: i32,
    pub upper_bound: i32,
}

impl Default for FRigVMFunctionTimeOffsetVector {
    /// Construct with UE 6 defaults (SecondsAgo=0.5, BufferSize=16, TimeRange=5).
    fn default() -> Self {
        Self {
            value: [0.0; 3],
            seconds_ago: 0.5,
            buffer_size: 16,
            time_range: 5.0,
            result: [0.0; 3],
            buffer: Vec::new(),
            delta_times: Vec::new(),
            last_insert_index: 0,
            upper_bound: 0,
        }
    }
}

impl FRigVMFunctionTimeOffsetVector {
    /// Reset history buffers matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.buffer.clear();
        self.delta_times.clear();
        self.upper_bound = 0;
        self.last_insert_index = 0;
    }

    /// Sample the buffered vector value SecondsAgo and record the current Value.
    pub fn execute(&mut self, delta_time: f32, log: Option<&mut FRigVMLog>) {
        self.result = self.value;
        let is_init = !self.buffer.is_empty();
        if !validate_time_offset_params(self.buffer_size, self.time_range, is_init, log) {
            return;
        }
        if !is_init {
            self.upper_bound = 0;
        }
        let max_size = self.buffer_size.clamp(2, 512);
        self.buffer.resize(max_size as usize, [0.0; 3]);
        self.delta_times.resize(max_size as usize, 0.0);
        if self.upper_bound > 0 {
            let (a_idx, b_idx, t) = find_time_offset_bracket(
                &self.delta_times,
                self.last_insert_index,
                self.upper_bound,
                self.seconds_ago,
            );
            let a = a_idx.map_or(self.value, |i| self.buffer[i]);
            let b = self.buffer[b_idx];
            self.result = math_lib::vec3_lerp(a, b, f64::from(t));
        }
        push_time_offset_sample(
            &self.value,
            &mut self.buffer,
            &mut self.delta_times,
            &mut self.last_insert_index,
            &mut self.upper_bound,
            max_size,
            self.time_range,
            delta_time,
        );
    }
}

/// Delayed transform history sampler matching UE 6 FRigVMFunction_TimeOffsetTransform.
#[derive(Debug, Clone, PartialEq)]
pub struct FRigVMFunctionTimeOffsetTransform {
    pub value: FTransform,
    pub seconds_ago: f32,
    pub buffer_size: i32,
    pub time_range: f32,
    pub result: FTransform,
    pub buffer: Vec<FTransform>,
    pub delta_times: Vec<f32>,
    pub last_insert_index: i32,
    pub upper_bound: i32,
}

impl Default for FRigVMFunctionTimeOffsetTransform {
    /// Construct with identity transforms and UE 6 defaults.
    fn default() -> Self {
        Self {
            value: FTransform::identity(),
            seconds_ago: 0.5,
            buffer_size: 16,
            time_range: 5.0,
            result: FTransform::identity(),
            buffer: Vec::new(),
            delta_times: Vec::new(),
            last_insert_index: 0,
            upper_bound: 0,
        }
    }
}

impl FRigVMFunctionTimeOffsetTransform {
    /// Reset history buffers matching UE 6 Initialize().
    pub fn initialize(&mut self) {
        self.buffer.clear();
        self.delta_times.clear();
        self.upper_bound = 0;
        self.last_insert_index = 0;
    }

    /// Sample the buffered transform SecondsAgo and record the current Value.
    pub fn execute(&mut self, delta_time: f32, log: Option<&mut FRigVMLog>) {
        self.result = self.value;
        let is_init = !self.buffer.is_empty();
        if !validate_time_offset_params(self.buffer_size, self.time_range, is_init, log) {
            return;
        }
        if !is_init {
            self.upper_bound = 0;
        }
        let max_size = self.buffer_size.clamp(2, 512);
        self.buffer
            .resize(max_size as usize, FTransform::identity());
        self.delta_times.resize(max_size as usize, 0.0);
        if self.upper_bound > 0 {
            let (a_idx, b_idx, t) = find_time_offset_bracket(
                &self.delta_times,
                self.last_insert_index,
                self.upper_bound,
                self.seconds_ago,
            );
            let a = a_idx.map_or(self.value, |i| self.buffer[i]);
            let b = self.buffer[b_idx];
            self.result = math_lib::FRigVMMathLibrary::lerp_transform(&a, &b, t);
        }
        push_time_offset_sample(
            &self.value,
            &mut self.buffer,
            &mut self.delta_times,
            &mut self.last_insert_index,
            &mut self.upper_bound,
            max_size,
            self.time_range,
            delta_time,
        );
    }
}
