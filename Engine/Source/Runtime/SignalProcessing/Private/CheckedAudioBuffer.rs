use crate::aligned_buffer::FAlignedFloatBuffer;
use crate::buffer_diagnostics::{EBufferCheckBehavior, ECheckBufferFlags, check_buffer};
use std::cell::Cell;

/// Float audio buffer wrapper with sticky diagnostic checks.
pub struct FCheckedAudioBuffer {
    descriptive_name: String,
    buffer: FAlignedFloatBuffer,
    behavior: EBufferCheckBehavior,
    check_flags: ECheckBufferFlags,
    failed_flags: Cell<ECheckBufferFlags>,
    b_failed_checks: Cell<bool>,
}

impl Default for FCheckedAudioBuffer {
    /// Create an unchecked empty audio buffer.
    fn default() -> Self {
        Self {
            descriptive_name: String::new(),
            buffer: Vec::new(),
            behavior: EBufferCheckBehavior::Nothing,
            check_flags: ECheckBufferFlags::NONE,
            failed_flags: Cell::new(ECheckBufferFlags::NONE),
            b_failed_checks: Cell::new(false),
        }
    }
}

impl FCheckedAudioBuffer {
    /// Create an unchecked empty audio buffer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the descriptive name used by failure reports.
    pub fn set_name(&mut self, in_name: &str) {
        self.descriptive_name = in_name.to_string();
    }

    /// Set the behavior associated with failed checks.
    pub fn set_check_behavior(&mut self, in_behavior: EBufferCheckBehavior) {
        self.behavior = in_behavior;
    }

    /// Set the diagnostic flags checked on every access.
    pub fn set_check_flags(&mut self, in_check_flags: ECheckBufferFlags) {
        self.check_flags = in_check_flags;
    }

    /// Return the descriptive buffer name.
    pub fn get_name(&self) -> &str {
        &self.descriptive_name
    }

    /// Return the configured failure behavior.
    pub fn get_check_behavior(&self) -> EBufferCheckBehavior {
        self.behavior
    }

    /// Return the flags that failed on the first failed check.
    pub fn get_failed_flags(&self) -> ECheckBufferFlags {
        self.failed_flags.get()
    }

    /// Return whether a diagnostic check has failed.
    pub fn has_failed_checks(&self) -> bool {
        self.b_failed_checks.get()
    }

    /// Return the number of samples after validating the buffer.
    pub fn num(&self) -> usize {
        self.do_check(&self.buffer);
        self.buffer.len()
    }

    /// Reserve storage without changing the current sample count.
    pub fn reserve(&mut self, in_size: usize) {
        self.buffer.reserve(in_size);
    }

    /// Clear the buffer, reset failure state and optionally reserve capacity.
    pub fn reset(&mut self, in_size: usize) {
        self.buffer.clear();
        self.buffer.reserve(in_size);
        self.b_failed_checks.set(false);
        self.failed_flags.set(ECheckBufferFlags::NONE);
    }

    /// Append zero-valued samples after validating the buffer.
    pub fn add_zeroed(&mut self, in_size: usize) {
        self.do_check(&self.buffer);
        let new_len = self.buffer.len() + in_size;
        self.buffer.resize(new_len, 0.0);
    }

    /// Set the sample count while zero-filling new entries.
    pub fn set_num_zeroed(&mut self, in_size: usize) {
        self.do_check(&self.buffer);
        self.buffer.resize(in_size, 0.0);
    }

    /// Set the sample count for callers that will overwrite every sample.
    pub fn set_num_uninitialized(&mut self, in_size: usize) {
        self.buffer.resize(in_size, 0.0);
    }

    /// Return the immutable buffer after validating it.
    pub fn get_buffer(&self) -> &FAlignedFloatBuffer {
        self.do_check(&self.buffer);
        &self.buffer
    }

    /// Return the mutable buffer after validating it.
    pub fn get_buffer_mut(&mut self) -> &mut FAlignedFloatBuffer {
        self.do_check(&self.buffer);
        &mut self.buffer
    }

    /// Return the sample data after validating the buffer.
    pub fn get_data(&mut self) -> &mut [f32] {
        self.do_check(&self.buffer);
        &mut self.buffer
    }

    /// Append a sample slice after checking both buffers.
    pub fn append(&mut self, in_view: &[f32]) {
        self.do_check(in_view);
        self.do_check(&self.buffer);
        self.buffer.extend_from_slice(in_view);
    }

    /// Append another checked buffer after checking both buffers.
    pub fn append_checked(&mut self, in_buffer: &FCheckedAudioBuffer) {
        self.do_check(in_buffer.get_buffer());
        self.do_check(&self.buffer);
        self.buffer.extend_from_slice(in_buffer.get_buffer());
    }

    /// Run sticky buffer diagnostics when checks are enabled.
    fn do_check(&self, in_buffer: &[f32]) {
        if self.b_failed_checks.get() || self.check_flags.is_empty() {
            return;
        }
        let mut failed_flags = ECheckBufferFlags::NONE;
        if !check_buffer(in_buffer, self.check_flags, &mut failed_flags) {
            self.failed_flags.set(failed_flags);
            self.b_failed_checks.set(true);
        }
    }
}
