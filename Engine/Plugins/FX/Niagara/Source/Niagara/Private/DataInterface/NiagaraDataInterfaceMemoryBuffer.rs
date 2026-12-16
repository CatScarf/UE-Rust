/// Synchronization mode matching UE `ENiagaraGpuSyncMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraGpuSyncMode {
    None,
    #[default]
    SyncCpuToGpu,
    SyncGpuToCpu,
    SyncBoth,
}

/// Per-frame SimCache offset descriptor matching UE `FNDIMemoryBufferSimCacheDataFrame`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNDIMemoryBufferSimCacheDataFrame {
    pub cpu_buffer_size: i32,
    pub cpu_data_offset: i32,
    pub gpu_buffer_size: i32,
    pub gpu_data_offset: i32,
}

/// SimCache storage container matching UE `UNDIMemoryBufferSimCacheData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNDIMemoryBufferSimCacheData {
    pub frame_data: Vec<FNDIMemoryBufferSimCacheDataFrame>,
    pub buffer_data: Vec<u32>,
}

/// Per-instance bounds-checked 32-bit element memory buffer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDIMemoryBufferInstanceData {
    pub buffer: Vec<u32>,
    pub b_dirty_cpu_to_gpu: bool,
    pub b_dirty_gpu_to_cpu: bool,
}

impl FNDIMemoryBufferInstanceData {
    /// Allocate `num_elements` zero-initialized 4-byte elements.
    pub fn new(num_elements: i32) -> Self {
        Self {
            buffer: vec![0u32; num_elements.max(0) as usize],
            b_dirty_cpu_to_gpu: true,
            b_dirty_gpu_to_cpu: false,
        }
    }

    /// Return the number of 4-byte elements in this buffer.
    pub fn get_num_elements(&self) -> i32 {
        self.buffer.len() as i32
    }

    /// Resize the buffer, zero-filling newly added elements.
    pub fn set_num_elements(&mut self, num_elements: i32) {
        self.buffer.resize(num_elements.max(0) as usize, 0);
        self.b_dirty_cpu_to_gpu = true;
    }

    /// Zero all elements in the buffer.
    pub fn clear(&mut self) {
        self.buffer.fill(0);
        self.b_dirty_cpu_to_gpu = true;
    }

    /// Bounds-checked 32-bit integer load returning `(b_valid, value)`.
    pub fn load_int(&self, index: i32) -> (bool, i32) {
        if index < 0 {
            return (false, 0);
        }
        match self.buffer.get(index as usize) {
            Some(&bits) => (true, bits as i32),
            None => (false, 0),
        }
    }

    /// Bounds-checked 32-bit float load returning `(b_valid, value)`.
    pub fn load_float(&self, index: i32) -> (bool, f32) {
        if index < 0 {
            return (false, 0.0);
        }
        match self.buffer.get(index as usize) {
            Some(&bits) => (true, f32::from_bits(bits)),
            None => (false, 0.0),
        }
    }

    /// Bounds-checked 32-bit integer store returning `true` when in range.
    pub fn store_int(&mut self, index: i32, value: i32) -> bool {
        if index < 0 {
            return false;
        }
        let Some(slot) = self.buffer.get_mut(index as usize) else {
            return false;
        };
        *slot = value as u32;
        self.b_dirty_cpu_to_gpu = true;
        true
    }

    /// Bounds-checked 32-bit float store returning `true` when in range.
    pub fn store_float(&mut self, index: i32, value: f32) -> bool {
        if index < 0 {
            return false;
        }
        let Some(slot) = self.buffer.get_mut(index as usize) else {
            return false;
        };
        *slot = value.to_bits();
        self.b_dirty_cpu_to_gpu = true;
        true
    }

    /// Atomic integer add returning `(b_valid, previous_value)`.
    pub fn atomic_add(&mut self, index: i32, delta: i32) -> (bool, i32) {
        if index < 0 {
            return (false, 0);
        }
        let Some(slot) = self.buffer.get_mut(index as usize) else {
            return (false, 0);
        };
        let prev = *slot as i32;
        *slot = prev.wrapping_add(delta) as u32;
        self.b_dirty_cpu_to_gpu = true;
        (true, prev)
    }

    /// Atomic integer minimum returning `(b_valid, previous_value)`.
    pub fn atomic_min(&mut self, index: i32, value: i32) -> (bool, i32) {
        if index < 0 {
            return (false, 0);
        }
        let Some(slot) = self.buffer.get_mut(index as usize) else {
            return (false, 0);
        };
        let prev = *slot as i32;
        *slot = prev.min(value) as u32;
        self.b_dirty_cpu_to_gpu = true;
        (true, prev)
    }

    /// Atomic integer maximum returning `(b_valid, previous_value)`.
    pub fn atomic_max(&mut self, index: i32, value: i32) -> (bool, i32) {
        if index < 0 {
            return (false, 0);
        }
        let Some(slot) = self.buffer.get_mut(index as usize) else {
            return (false, 0);
        };
        let prev = *slot as i32;
        *slot = prev.max(value) as u32;
        self.b_dirty_cpu_to_gpu = true;
        (true, prev)
    }

    /// Atomic compare-and-swap returning `(b_swapped, previous_value)`.
    pub fn atomic_cas(&mut self, index: i32, compare: i32, value: i32) -> (bool, i32) {
        if index < 0 {
            return (false, 0);
        }
        let Some(slot) = self.buffer.get_mut(index as usize) else {
            return (false, 0);
        };
        let prev = *slot as i32;
        if prev == compare {
            *slot = value as u32;
            self.b_dirty_cpu_to_gpu = true;
            (true, prev)
        } else {
            (false, prev)
        }
    }
}

/// Niagara Data Interface providing bounds-checked raw 4-byte element storage (`UNiagaraDataInterfaceMemoryBuffer`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceMemoryBuffer {
    pub default_num_elements: i32,
    pub gpu_sync_mode: ENiagaraGpuSyncMode,
}

impl UNiagaraDataInterfaceMemoryBuffer {
    /// Construct a MemoryBuffer DI with default capacity and sync mode.
    pub fn new(default_num_elements: i32, gpu_sync_mode: ENiagaraGpuSyncMode) -> Self {
        Self {
            default_num_elements: default_num_elements.max(0),
            gpu_sync_mode,
        }
    }

    /// Initialize per-instance buffer storage.
    pub fn init_per_instance_data(&self) -> FNDIMemoryBufferInstanceData {
        FNDIMemoryBufferInstanceData::new(self.default_num_elements)
    }

    /// Capture one frame of instance buffer contents into `storage`.
    pub fn sim_cache_write_frame(
        &self,
        storage: &mut UNDIMemoryBufferSimCacheData,
        frame_index: usize,
        inst: &FNDIMemoryBufferInstanceData,
    ) {
        if storage.frame_data.len() <= frame_index {
            storage.frame_data.resize(
                frame_index + 1,
                FNDIMemoryBufferSimCacheDataFrame {
                    cpu_buffer_size: 0,
                    cpu_data_offset: -1,
                    gpu_buffer_size: 0,
                    gpu_data_offset: -1,
                },
            );
        }
        let offset = storage.buffer_data.len() as i32;
        storage.buffer_data.extend_from_slice(&inst.buffer);
        storage.frame_data[frame_index] = FNDIMemoryBufferSimCacheDataFrame {
            cpu_buffer_size: inst.buffer.len() as i32,
            cpu_data_offset: offset,
            gpu_buffer_size: 0,
            gpu_data_offset: -1,
        };
    }

    /// Restore one frame from `storage` back into `inst`.
    pub fn sim_cache_read_frame(
        &self,
        storage: &UNDIMemoryBufferSimCacheData,
        frame_index: usize,
        inst: &mut FNDIMemoryBufferInstanceData,
    ) -> bool {
        let Some(frame) = storage.frame_data.get(frame_index) else {
            return false;
        };
        if frame.cpu_data_offset < 0 || frame.cpu_buffer_size < 0 {
            inst.buffer.clear();
            return true;
        }
        let start = frame.cpu_data_offset as usize;
        let end = start.saturating_add(frame.cpu_buffer_size as usize);
        if end > storage.buffer_data.len() {
            return false;
        }
        inst.buffer = storage.buffer_data[start..end].to_vec();
        inst.b_dirty_cpu_to_gpu = true;
        true
    }
}
