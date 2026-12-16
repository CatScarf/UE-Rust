use hashbrown::HashMap;

/// Update phase for GPU draw-indirect argument generation matching UE `ENiagaraGPUCountUpdatePhase`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum ENiagaraGPUCountUpdatePhase {
    PreOpaque = 0,
    PostOpaque = 1,
}

/// GPU compute tick stage readiness flag for draw-indirect tasks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraGpuComputeTickStage {
    #[default]
    PreInitViews = 0,
    PostInitViews = 1,
    PostOpaqueRender = 2,
}

/// Deduplicated draw-indirect argument generation task matching UE `FNiagaraDrawIndirectArgGenTaskInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FNiagaraDrawIndirectArgGenTaskInfo {
    pub instance_count_buffer_offset: u32,
    pub num_indices_per_instance: u32,
    pub start_index_location: u32,
    pub flags: u32,
}

impl FNiagaraDrawIndirectArgGenTaskInfo {
    pub const FLAG_INSTANCED_STEREO: u32 = 1 << 0;
    pub const FLAG_CULLED: u32 = 1 << 1;

    /// Construct a draw-indirect task descriptor with encoded stereo/culled flags.
    pub const fn new(
        instance_count_buffer_offset: u32,
        num_indices_per_instance: u32,
        start_index_location: u32,
        b_instanced_stereo: bool,
        b_culled: bool,
    ) -> Self {
        let mut flags = 0u32;
        if b_instanced_stereo {
            flags |= Self::FLAG_INSTANCED_STEREO;
        }
        if b_culled {
            flags |= Self::FLAG_CULLED;
        }
        Self {
            instance_count_buffer_offset,
            num_indices_per_instance,
            start_index_location,
            flags,
        }
    }

    /// Return whether instanced stereo doubles the emitted instance count.
    pub const fn is_instanced_stereo(self) -> bool {
        (self.flags & Self::FLAG_INSTANCED_STEREO) != 0
    }

    /// Return whether this task reads from the culled instance count buffer.
    pub const fn is_culled(self) -> bool {
        (self.flags & Self::FLAG_CULLED) != 0
    }
}

/// Standard 5-DWORD indexed indirect draw argument block (`DrawIndexedIndirect`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FDrawIndirectArgs {
    pub index_count_per_instance: u32,
    pub instance_count: u32,
    pub start_index_location: u32,
    pub base_vertex_location: i32,
    pub start_instance_location: u32,
}

/// Returned handle locating one indirect argument slot inside `DrawIndirectPool`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FIndirectArgSlot {
    pub pool_index: u32,
    pub offset: u32,
}

impl Default for FIndirectArgSlot {
    /// Construct an invalid slot (`u32::MAX`).
    fn default() -> Self {
        Self {
            pool_index: u32::MAX,
            offset: u32::MAX,
        }
    }
}

impl FIndirectArgSlot {
    /// Return whether this indirect arg slot points to a valid entry.
    pub const fn is_valid(self) -> bool {
        self.offset != u32::MAX
    }
}

/// Pooled draw-indirect argument buffer chunk.
#[derive(Clone, Debug, Default)]
struct FIndirectArgsPoolEntry {
    args: Vec<FDrawIndirectArgs>,
    used_entries_total: u32,
    used_entries: [u32; 2],
}

/// GPU particle instance count & draw-indirect manager matching UE 6 `FNiagaraGPUInstanceCountManager`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraGPUInstanceCountManager {
    used_instance_counts: usize,
    allocated_instance_counts: usize,
    required_culled_counts: u32,
    b_acquired_culled_counts: bool,
    count_buffer: Vec<u32>,
    culled_count_buffer: Vec<u32>,
    multi_view_count_buffer: Vec<u32>,
    free_entries: Vec<u32>,
    instance_count_clear_tasks: Vec<u32>,
    instance_count_init_tasks: Vec<(u32, u32)>,
    draw_indirect_tasks: [Vec<(FNiagaraDrawIndirectArgGenTaskInfo, FIndirectArgSlot)>; 2],
    draw_indirect_arg_map: HashMap<FNiagaraDrawIndirectArgGenTaskInfo, FIndirectArgSlot>,
    draw_indirect_pool: Vec<FIndirectArgsPoolEntry>,
}

impl FNiagaraGPUInstanceCountManager {
    /// Construct a new GPU instance count manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Ensure the count buffer can hold at least `reserved_instance_counts` entries.
    pub fn resize_buffers(&mut self, reserved_instance_counts: usize) {
        let needed = reserved_instance_counts.max(self.used_instance_counts);
        if needed > self.allocated_instance_counts {
            let new_cap = needed.next_power_of_two().max(64);
            self.count_buffer.resize(new_cap, 0);
            self.allocated_instance_counts = new_cap;
        }
    }

    /// Acquire a count buffer offset from the free list or grow the count buffer.
    pub fn acquire_entry(&mut self) -> u32 {
        if let Some(offset) = self.free_entries.pop() {
            return offset;
        }
        let offset = self.used_instance_counts as u32;
        self.used_instance_counts += 1;
        if self.used_instance_counts > self.allocated_instance_counts {
            self.resize_buffers(self.used_instance_counts);
        }
        offset
    }

    /// Queue a count buffer entry for deferred clear & free-list return on PreOpaque.
    pub fn free_entry(&mut self, buffer_offset: &mut u32) {
        if *buffer_offset != u32::MAX {
            self.instance_count_clear_tasks.push(*buffer_offset);
            *buffer_offset = u32::MAX;
        }
    }

    /// Queue a slice of count buffer offsets for deferred release.
    pub fn free_entry_array(&mut self, entries: &[u32]) {
        for &offset in entries {
            if offset != u32::MAX {
                self.instance_count_clear_tasks.push(offset);
            }
        }
    }

    /// Return whether entries are awaiting clear before returning to the free list.
    pub fn has_entries_pending_free(&self) -> bool {
        !self.instance_count_clear_tasks.is_empty()
    }

    /// Acquire one per-frame culled instance count slot before culled counts are bound.
    pub fn acquire_culled_entry(&mut self) -> Option<u32> {
        if self.b_acquired_culled_counts {
            return None;
        }
        let slot = self.required_culled_counts;
        self.required_culled_counts += 1;
        Some(slot)
    }

    /// Allocate and expose the culled count buffer for this frame.
    pub fn acquire_culled_counts_buffer(&mut self) -> &mut [u32] {
        let len = self.required_culled_counts as usize;
        if self.culled_count_buffer.len() < len {
            self.culled_count_buffer
                .resize(len.next_power_of_two().max(16), 0);
        }
        self.b_acquired_culled_counts = true;
        &mut self.culled_count_buffer[..len]
    }

    /// Queue a CPU-driven initialization write `(offset, value)` into the GPU count buffer.
    pub fn add_instance_count_init_task(&mut self, offset: u32, value: u32) {
        self.instance_count_init_tasks.push((offset, value));
    }

    /// Apply all queued count initialization tasks to `count_buffer`.
    pub fn process_init_instance_count_tasks(&mut self) {
        for (offset, value) in self.instance_count_init_tasks.drain(..) {
            if let Some(slot) = self.count_buffer.get_mut(offset as usize) {
                *slot = value;
            }
        }
    }

    /// Read the current instance count at `offset`.
    pub fn get_count(&self, offset: u32) -> u32 {
        self.count_buffer.get(offset as usize).copied().unwrap_or(0)
    }

    /// Write an instance count directly at `offset` (simulating GPU compute output).
    pub fn set_count(&mut self, offset: u32, count: u32) {
        if let Some(slot) = self.count_buffer.get_mut(offset as usize) {
            *slot = count;
        }
    }

    /// Mirror `count_buffer` into `multi_view_count_buffer` for multi-view rendering.
    pub fn copy_to_multi_view_count_buffer(&mut self) {
        self.multi_view_count_buffer = self.count_buffer.clone();
    }

    /// Return the mirrored multi-view count buffer slice.
    pub fn multi_view_counts(&self) -> &[u32] {
        &self.multi_view_count_buffer
    }

    /// Enqueue or deduplicate a draw-indirect argument generation task and return its slot.
    pub fn add_draw_indirect(
        &mut self,
        task: FNiagaraDrawIndirectArgGenTaskInfo,
        ready_tick_stage: ENiagaraGpuComputeTickStage,
    ) -> FIndirectArgSlot {
        if let Some(&existing) = self.draw_indirect_arg_map.get(&task) {
            return existing;
        }
        let phase = match ready_tick_stage {
            ENiagaraGpuComputeTickStage::PostOpaqueRender => {
                ENiagaraGPUCountUpdatePhase::PostOpaque
            }
            ENiagaraGpuComputeTickStage::PreInitViews
            | ENiagaraGpuComputeTickStage::PostInitViews => ENiagaraGPUCountUpdatePhase::PreOpaque,
        };
        if self.draw_indirect_pool.is_empty() {
            self.draw_indirect_pool
                .push(FIndirectArgsPoolEntry::default());
        }
        let pool_index = 0u32;
        let entry = &mut self.draw_indirect_pool[0];
        let offset = entry.used_entries_total;
        entry.used_entries_total += 1;
        entry.used_entries[phase as usize] += 1;
        if entry.args.len() <= offset as usize {
            entry
                .args
                .resize((offset as usize) + 1, FDrawIndirectArgs::default());
        }
        let slot = FIndirectArgSlot { pool_index, offset };
        self.draw_indirect_arg_map.insert(task, slot);
        self.draw_indirect_tasks[phase as usize].push((task, slot));
        slot
    }

    /// Execute draw-indirect arg generation for `phase` and reclaim cleared counts on PreOpaque.
    pub fn update_draw_indirect_buffers(&mut self, phase: ENiagaraGPUCountUpdatePhase) {
        if phase == ENiagaraGPUCountUpdatePhase::PreOpaque {
            for offset in self.instance_count_clear_tasks.drain(..) {
                if let Some(slot) = self.count_buffer.get_mut(offset as usize) {
                    *slot = 0;
                }
                self.free_entries.push(offset);
            }
        }

        let tasks = std::mem::take(&mut self.draw_indirect_tasks[phase as usize]);
        for (task, slot) in tasks {
            let raw_count = if task.is_culled() {
                self.culled_count_buffer
                    .get(task.instance_count_buffer_offset as usize)
                    .copied()
                    .unwrap_or(0)
            } else {
                self.count_buffer
                    .get(task.instance_count_buffer_offset as usize)
                    .copied()
                    .unwrap_or(0)
            };
            let instance_count = if task.is_instanced_stereo() {
                raw_count.saturating_mul(2)
            } else {
                raw_count
            };
            if let Some(pool) = self.draw_indirect_pool.get_mut(slot.pool_index as usize)
                && let Some(dst) = pool.args.get_mut(slot.offset as usize)
            {
                *dst = FDrawIndirectArgs {
                    index_count_per_instance: task.num_indices_per_instance,
                    instance_count,
                    start_index_location: task.start_index_location,
                    base_vertex_location: 0,
                    start_instance_location: 0,
                };
            }
        }

        if phase == ENiagaraGPUCountUpdatePhase::PostOpaque {
            self.draw_indirect_arg_map.clear();
            self.required_culled_counts = 0;
            self.b_acquired_culled_counts = false;
            for pool in &mut self.draw_indirect_pool {
                pool.used_entries_total = 0;
                pool.used_entries = [0, 0];
            }
        }
    }

    /// Inspect generated draw-indirect arguments at `slot`.
    pub fn get_draw_indirect_args(&self, slot: FIndirectArgSlot) -> Option<FDrawIndirectArgs> {
        self.draw_indirect_pool
            .get(slot.pool_index as usize)
            .and_then(|p| p.args.get(slot.offset as usize))
            .copied()
    }

    /// Return the number of free entries currently available for immediate reuse.
    pub fn free_entry_count(&self) -> usize {
        self.free_entries.len()
    }
}
