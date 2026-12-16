use std::time::Instant;

/// Instruction and callable visitation tracker matching UE 6 FRigVMInstructionVisitInfo.
#[derive(Debug, Default, Clone)]
pub struct FRigVMInstructionVisitInfo {
    instruction_visited_during_last_run: Vec<i32>,
    instruction_visit_order: Vec<i32>,
    callable_visited_during_last_run: Vec<i32>,
    callable_visit_order: Vec<i32>,
    first_entry_event_in_queue: String,
}

impl FRigVMInstructionVisitInfo {
    /// Construct an empty instruction visitation tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reset all tracked visit counts, visit orders, and entry event state.
    pub fn reset(&mut self) {
        self.instruction_visited_during_last_run.clear();
        self.instruction_visit_order.clear();
        self.callable_visited_during_last_run.clear();
        self.callable_visit_order.clear();
        self.first_entry_event_in_queue.clear();
    }

    /// Allocate zeroed tracking arrays for the specified instruction and callable counts.
    pub fn setup_instruction_tracking(&mut self, instruction_count: usize, callable_count: usize) {
        self.instruction_visited_during_last_run.clear();
        self.instruction_visited_during_last_run
            .resize(instruction_count, 0);
        self.instruction_visit_order.clear();
        self.instruction_visit_order.reserve(instruction_count);
        self.callable_visited_during_last_run.clear();
        self.callable_visited_during_last_run
            .resize(callable_count, 0);
        self.callable_visit_order.clear();
        self.callable_visit_order.reserve(callable_count);
    }

    /// Increment the visit counter for a valid instruction index.
    pub fn set_instruction_visited_during_last_run(&mut self, instruction_index: usize) {
        if let Some(slot) = self
            .instruction_visited_during_last_run
            .get_mut(instruction_index)
        {
            *slot += 1;
        }
    }

    /// Return the visit count for an instruction index, or 0 if out of range.
    pub fn get_instruction_visited_count_during_last_run(&self, instruction_index: usize) -> i32 {
        self.instruction_visited_during_last_run
            .get(instruction_index)
            .copied()
            .unwrap_or(0)
    }

    /// Return all instruction visit counts from the last run.
    pub fn instruction_visited_counts(&self) -> &[i32] {
        &self.instruction_visited_during_last_run
    }

    /// Append an instruction index to the visitation order log.
    pub fn add_instruction_index_to_visit_order(&mut self, instruction_index: i32) {
        self.instruction_visit_order.push(instruction_index);
    }

    /// Return the ordered list of visited instruction indices.
    pub fn instruction_visit_order(&self) -> &[i32] {
        &self.instruction_visit_order
    }

    /// Increment the visit counter for a valid callable index.
    pub fn set_callable_visited_during_last_run(&mut self, callable_index: usize) {
        if let Some(slot) = self
            .callable_visited_during_last_run
            .get_mut(callable_index)
        {
            *slot += 1;
        }
    }

    /// Return the visit count for a callable index, or 0 if out of range.
    pub fn get_callable_visited_count_during_last_run(&self, callable_index: usize) -> i32 {
        self.callable_visited_during_last_run
            .get(callable_index)
            .copied()
            .unwrap_or(0)
    }

    /// Append a callable index to the visitation order log.
    pub fn add_callable_index_to_visit_order(&mut self, callable_index: i32) {
        self.callable_visit_order.push(callable_index);
    }

    /// Return the ordered list of visited callable indices.
    pub fn callable_visit_order(&self) -> &[i32] {
        &self.callable_visit_order
    }

    /// Set the first event name in the current evaluation event queue.
    pub fn set_first_entry_event_in_event_queue(&mut self, event_name: impl Into<String>) {
        self.first_entry_event_in_queue = event_name.into();
    }

    /// Return the first event name in the current evaluation event queue.
    pub fn first_entry_event_in_event_queue(&self) -> &str {
        &self.first_entry_event_in_queue
    }
}

/// RAII guard restoring the previous first entry event name on drop.
pub struct FFirstEntryEventGuard<'a> {
    old_entry: String,
    visit_info: &'a mut FRigVMInstructionVisitInfo,
}

impl<'a> FFirstEntryEventGuard<'a> {
    /// Push a temporary first entry event name onto the visit info tracker.
    pub fn new(visit_info: &'a mut FRigVMInstructionVisitInfo, first_event: &str) -> Self {
        let old_entry = std::mem::replace(
            &mut visit_info.first_entry_event_in_queue,
            first_event.to_string(),
        );
        Self {
            old_entry,
            visit_info,
        }
    }

    /// Borrow the guarded instruction visit info tracker.
    pub fn visit_info(&self) -> &FRigVMInstructionVisitInfo {
        self.visit_info
    }
}

impl Drop for FFirstEntryEventGuard<'_> {
    /// Restore the prior entry event name when the scope exits.
    fn drop(&mut self) {
        self.visit_info.first_entry_event_in_queue = std::mem::take(&mut self.old_entry);
    }
}

/// Per-instruction cycle and duration profiler matching UE 6 FRigVMProfilingInfo.
#[derive(Debug, Default, Clone)]
pub struct FRigVMProfilingInfo {
    instruction_cycles_during_last_run: Vec<u64>,
    callable_cycles_during_last_run: Vec<u64>,
    start_cycles: u64,
    overall_cycles: u64,
    last_execution_micro_seconds: f64,
    start_instant: Option<Instant>,
}

impl FRigVMProfilingInfo {
    /// Construct an empty profiling info record.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear instruction cycles and overall timing accumulators.
    pub fn reset(&mut self) {
        self.instruction_cycles_during_last_run.clear();
        self.start_cycles = 0;
        self.overall_cycles = 0;
        self.start_instant = None;
    }

    /// Prepare per-instruction and per-callable cycle arrays initialized to u64::MAX when enabled.
    pub fn setup_instruction_tracking(
        &mut self,
        instruction_count: usize,
        callable_count: usize,
        enable_profiling: bool,
    ) {
        self.instruction_cycles_during_last_run.clear();
        self.callable_cycles_during_last_run.clear();
        if enable_profiling {
            self.instruction_cycles_during_last_run
                .resize(instruction_count, u64::MAX);
            self.callable_cycles_during_last_run
                .resize(callable_count, u64::MAX);
        }
    }

    /// Begin a profiling capture window.
    pub fn start_profiling(&mut self, enable_profiling: bool) {
        self.start_cycles = 0;
        self.overall_cycles = 0;
        self.start_instant = if enable_profiling {
            Some(Instant::now())
        } else {
            None
        };
    }

    /// Stop the profiling window and compute elapsed microseconds from explicit cycles or wall clock.
    pub fn stop_profiling(&mut self) {
        if self.overall_cycles > 0 {
            self.last_execution_micro_seconds = self.overall_cycles as f64 / 1000.0;
        } else if let Some(start) = self.start_instant.take() {
            let elapsed_ns = start.elapsed().as_nanos() as u64;
            self.overall_cycles = elapsed_ns;
            self.last_execution_micro_seconds = elapsed_ns as f64 / 1000.0;
        } else {
            let cycles = self.overall_cycles.saturating_sub(self.start_cycles);
            self.last_execution_micro_seconds = cycles as f64 / 1000.0;
        }
    }

    /// Return the cycle count recorded for an instruction, or u64::MAX if unrecorded.
    pub fn get_instruction_cycles_during_last_run(&self, instruction_index: usize) -> u64 {
        self.instruction_cycles_during_last_run
            .get(instruction_index)
            .copied()
            .unwrap_or(u64::MAX)
    }

    /// Set the cycle count recorded for an instruction index.
    pub fn set_instruction_cycles_during_last_run(
        &mut self,
        instruction_index: usize,
        cycles: u64,
    ) {
        if let Some(slot) = self
            .instruction_cycles_during_last_run
            .get_mut(instruction_index)
        {
            *slot = cycles;
        }
    }

    /// Accumulate cycles for an instruction index.
    pub fn add_instruction_cycles_during_last_run(
        &mut self,
        instruction_index: usize,
        cycles: u64,
    ) {
        if let Some(slot) = self
            .instruction_cycles_during_last_run
            .get_mut(instruction_index)
        {
            *slot = slot.saturating_add(cycles);
        }
    }

    /// Return the cycle count recorded for a callable, or u64::MAX if unrecorded.
    pub fn get_callable_cycles_during_last_run(&self, callable_index: usize) -> u64 {
        self.callable_cycles_during_last_run
            .get(callable_index)
            .copied()
            .unwrap_or(u64::MAX)
    }

    /// Set the cycle count recorded for a callable index.
    pub fn set_callable_cycles_during_last_run(&mut self, callable_index: usize, cycles: u64) {
        if let Some(slot) = self.callable_cycles_during_last_run.get_mut(callable_index) {
            *slot = cycles;
        }
    }

    /// Accumulate cycles for a callable index.
    pub fn add_callable_cycles_during_last_run(&mut self, callable_index: usize, cycles: u64) {
        if let Some(slot) = self.callable_cycles_during_last_run.get_mut(callable_index) {
            *slot = slot.saturating_add(cycles);
        }
    }

    /// Set the overall cycle counter.
    pub fn set_overall_cycles(&mut self, cycles: u64) {
        self.overall_cycles = cycles;
    }

    /// Add to the overall cycle counter.
    pub fn add_overall_cycles(&mut self, cycles: u64) {
        self.overall_cycles = self.overall_cycles.saturating_add(cycles);
    }

    /// Return the overall cycle count.
    pub fn overall_cycles(&self) -> u64 {
        self.overall_cycles
    }

    /// Return the last execution duration in microseconds.
    pub fn last_execution_micro_seconds(&self) -> f64 {
        self.last_execution_micro_seconds
    }

    /// Set the last execution duration in microseconds.
    pub fn set_last_execution_micro_seconds(&mut self, micro_seconds: f64) {
        self.last_execution_micro_seconds = micro_seconds;
    }
}
