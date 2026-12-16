use std::sync::atomic;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};

/// Allocation backend selector matching `Audio::AudioBufferRowPool::ERowSource`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ERowSource {
    Pool,
    Heap,
}

/// Maximum number of distinct row byte sizes tracked by the shared row pool.
pub const MAX_ROW_SIZES: usize = 16;

const DEFAULT_PAGE_BYTES: usize = 32 * 1024;

/// Owned sample allocation tagged with pool origin metadata.
#[derive(Debug)]
pub struct FPooledRowBuffer {
    pub samples: Vec<f32>,
    source_index: Option<usize>,
    slot_bytes: usize,
    from_pool: bool,
}

impl FPooledRowBuffer {
    /// Wrap a newly carved vector with pool origin metadata.
    fn new(
        samples: Vec<f32>,
        source_index: Option<usize>,
        slot_bytes: usize,
        from_pool: bool,
    ) -> Self {
        Self {
            samples,
            source_index,
            slot_bytes,
            from_pool,
        }
    }
}

struct FRowFreeListState {
    slot_bytes: usize,
    slots_per_page: usize,
    carved_slots: usize,
    pages_held_bytes: i64,
    num_out: i32,
    peak_out: i32,
    previous_peak_out: i32,
    held_for_reclaim: bool,
    free_slots: Vec<Vec<f32>>,
}

impl FRowFreeListState {
    /// Create a free list sized for `in_slot_bytes`.
    fn new(in_slot_bytes: usize) -> Self {
        let slot_bytes = in_slot_bytes.max(std::mem::size_of::<f32>());
        let slots_per_page = (DEFAULT_PAGE_BYTES / slot_bytes).max(1);
        Self {
            slot_bytes,
            slots_per_page,
            carved_slots: 0,
            pages_held_bytes: 0,
            num_out: 0,
            peak_out: 0,
            previous_peak_out: 0,
            held_for_reclaim: false,
            free_slots: Vec::new(),
        }
    }

    /// Pop an existing pooled row or carve a page worth of slots.
    fn pop(&mut self) -> Vec<f32> {
        GLOBAL_METRICS.shared_ops.fetch_add(1, Ordering::Relaxed);
        if self.free_slots.is_empty() {
            let add_bytes = (self.slots_per_page * self.slot_bytes) as i64;
            let float_len = self.slot_bytes.div_ceil(std::mem::size_of::<f32>());
            for _ in 0..self.slots_per_page {
                self.free_slots.push(vec![0.0; float_len]);
            }
            self.carved_slots += self.slots_per_page;
            self.pages_held_bytes += add_bytes;
            GLOBAL_METRICS
                .page_bytes_held
                .fetch_add(add_bytes, Ordering::Relaxed);
        }
        let buf = self.free_slots.pop().unwrap_or_default();
        self.num_out += 1;
        if self.num_out > self.peak_out {
            self.peak_out = self.num_out;
        }
        buf
    }

    /// Return a pooled row buffer to the free list.
    fn push(&mut self, buf: Vec<f32>) {
        GLOBAL_METRICS.shared_ops.fetch_add(1, Ordering::Relaxed);
        self.free_slots.push(buf);
        self.num_out = (self.num_out - 1).max(0);
    }

    /// Free all carved pages if no rows remain checked out.
    fn trim(&mut self) -> i64 {
        if self.num_out > 0 || self.free_slots.len() != self.carved_slots {
            return 0;
        }
        let freed = self.pages_held_bytes;
        self.free_slots.clear();
        self.carved_slots = 0;
        self.pages_held_bytes = 0;
        self.peak_out = 0;
        self.previous_peak_out = 0;
        GLOBAL_METRICS
            .page_bytes_held
            .fetch_sub(freed, Ordering::Relaxed);
        freed
    }

    /// Reclaim surplus idle rows while preserving peak hysteresis reserve.
    fn reclaim(&mut self) -> i64 {
        let interval_peak = self.peak_out;
        self.peak_out = self.num_out;
        let reserve_slots =
            (interval_peak.max(self.previous_peak_out) - self.num_out).max(0) as usize;
        self.previous_peak_out = interval_peak;
        let spare = self.free_slots.len().saturating_sub(reserve_slots);
        let pages_to_drop = spare / self.slots_per_page;
        if pages_to_drop == 0 {
            return 0;
        }
        let slots_to_drop = pages_to_drop * self.slots_per_page;
        let new_len = self.free_slots.len().saturating_sub(slots_to_drop);
        self.free_slots.truncate(new_len);
        self.carved_slots = self.carved_slots.saturating_sub(slots_to_drop);
        let bytes_freed = (pages_to_drop * self.slots_per_page * self.slot_bytes) as i64;
        self.pages_held_bytes = (self.pages_held_bytes - bytes_freed).max(0);
        GLOBAL_METRICS
            .page_bytes_held
            .fetch_sub(bytes_freed, Ordering::Relaxed);
        bytes_freed
    }
}

struct FPoolMetrics {
    page_bytes_held: atomic::AtomicI64,
    bytes_out: atomic::AtomicI64,
    shared_ops: atomic::AtomicU64,
    heap_fallbacks: atomic::AtomicU64,
    lock_waits: atomic::AtomicU64,
    reclaim_launches: atomic::AtomicU64,
    reclaim_seconds_bits: atomic::AtomicU32,
    use_row_pool: atomic::AtomicBool,
}

static GLOBAL_METRICS: FPoolMetrics = FPoolMetrics {
    page_bytes_held: atomic::AtomicI64::new(0),
    bytes_out: atomic::AtomicI64::new(0),
    shared_ops: atomic::AtomicU64::new(0),
    heap_fallbacks: atomic::AtomicU64::new(0),
    lock_waits: atomic::AtomicU64::new(0),
    reclaim_launches: atomic::AtomicU64::new(0),
    reclaim_seconds_bits: atomic::AtomicU32::new(1.0f32.to_bits()),
    use_row_pool: atomic::AtomicBool::new(true),
};

/// Process-wide free list registry capped at `MAX_ROW_SIZES`.
fn pool_lists() -> &'static Mutex<Vec<FRowFreeListState>> {
    static LISTS: OnceLock<Mutex<Vec<FRowFreeListState>>> = OnceLock::new();
    LISTS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Allocate a heap-backed buffer with aligned element count.
fn allocate_heap(in_num_bytes: usize) -> FPooledRowBuffer {
    let float_len = in_num_bytes.div_ceil(std::mem::size_of::<f32>());
    FPooledRowBuffer::new(vec![0.0; float_len], None, in_num_bytes, false)
}

/// Enable or disable pool usage globally for subsequent allocations.
pub fn set_use_row_pool(enabled: bool) {
    GLOBAL_METRICS
        .use_row_pool
        .store(enabled, Ordering::Relaxed);
}

/// Return whether the row pool is enabled globally.
pub fn is_row_pool_enabled() -> bool {
    GLOBAL_METRICS.use_row_pool.load(Ordering::Relaxed)
}

/// Configure the reclaim cadence threshold in seconds.
pub fn set_reclaim_seconds(seconds: f32) {
    GLOBAL_METRICS
        .reclaim_seconds_bits
        .store(seconds.max(0.0).to_bits(), Ordering::Relaxed);
}

/// Look up or reserve a free-list slot index for `in_num_bytes`.
pub fn find_source(in_num_bytes: usize) -> Option<usize> {
    if in_num_bytes == 0 || !is_row_pool_enabled() {
        return None;
    }
    let aligned = in_num_bytes.next_multiple_of(std::mem::size_of::<f32>());
    let mut lists = match pool_lists().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(index) = lists.iter().position(|list| list.slot_bytes == aligned) {
        return Some(index);
    }
    if lists.len() >= MAX_ROW_SIZES {
        return None;
    }
    let index = lists.len();
    lists.push(FRowFreeListState::new(aligned));
    Some(index)
}

/// Allocate a row buffer from `in_source` when valid, or fall back to heap.
pub fn allocate_from_source(in_source: Option<usize>, in_num_bytes: usize) -> FPooledRowBuffer {
    let Some(source_index) = in_source else {
        return allocate_heap(in_num_bytes);
    };
    let mut lists = match pool_lists().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let Some(list) = lists.get_mut(source_index) else {
        return allocate_heap(in_num_bytes);
    };
    if list.held_for_reclaim {
        GLOBAL_METRICS
            .heap_fallbacks
            .fetch_add(1, Ordering::Relaxed);
        return allocate_heap(in_num_bytes);
    }
    let samples = list.pop();
    let slot_bytes = list.slot_bytes;
    GLOBAL_METRICS
        .bytes_out
        .fetch_add(slot_bytes as i64, Ordering::Relaxed);
    FPooledRowBuffer::new(samples, Some(source_index), slot_bytes, true)
}

/// Allocate a row buffer from either the shared pool or directly from the heap.
pub fn allocate(in_num_bytes: usize, in_source: ERowSource) -> FPooledRowBuffer {
    match in_source {
        ERowSource::Pool => allocate_from_source(find_source(in_num_bytes), in_num_bytes),
        ERowSource::Heap => allocate_heap(in_num_bytes),
    }
}

/// Return a previously allocated row buffer to its pool list or drop heap storage.
pub fn free(buffer: FPooledRowBuffer) {
    if !buffer.from_pool {
        return;
    }
    let Some(source_index) = buffer.source_index else {
        return;
    };
    let mut lists = match pool_lists().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(list) = lists.get_mut(source_index) {
        GLOBAL_METRICS
            .bytes_out
            .fetch_sub(buffer.slot_bytes as i64, Ordering::Relaxed);
        list.push(buffer.samples);
    }
}

/// Free all pages across every row size with no checked-out rows.
pub fn trim_all() -> i64 {
    let mut lists = match pool_lists().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    lists.iter_mut().map(FRowFreeListState::trim).sum()
}

/// Reclaim surplus idle rows across every registered row size.
pub fn reclaim() -> i64 {
    let mut lists = match pool_lists().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    lists.iter_mut().map(FRowFreeListState::reclaim).sum()
}

/// Run a pool reclaim pass when periodic reclaim is enabled and record launch count.
pub fn reclaim_if_due() {
    let interval = f32::from_bits(GLOBAL_METRICS.reclaim_seconds_bits.load(Ordering::Relaxed));
    if interval <= 0.0 {
        return;
    }
    GLOBAL_METRICS
        .reclaim_launches
        .fetch_add(1, Ordering::Relaxed);
    let _ = reclaim();
}

/// Report completion of synchronous or queued reclaim passes.
pub fn wait_for_reclaim(_timeout_ms: u64) -> bool {
    true
}

/// Return total bytes retained across all pool pages.
pub fn get_page_bytes_held() -> i64 {
    GLOBAL_METRICS.page_bytes_held.load(Ordering::Relaxed)
}

/// Return total slot bytes currently checked out from pool lists.
pub fn get_bytes_out() -> i64 {
    GLOBAL_METRICS.bytes_out.load(Ordering::Relaxed)
}

/// Consume shared list pop/push operation count since the last query.
pub fn consume_shared_ops() -> u64 {
    GLOBAL_METRICS.shared_ops.swap(0, Ordering::Relaxed)
}

/// Consume heap fallback count incurred while lists were held for reclaim.
pub fn consume_heap_fallbacks() -> u64 {
    GLOBAL_METRICS.heap_fallbacks.swap(0, Ordering::Relaxed)
}

/// Consume lock wait count observed while carving pages.
pub fn consume_lock_waits() -> u64 {
    GLOBAL_METRICS.lock_waits.swap(0, Ordering::Relaxed)
}

/// Return how many times `reclaim_if_due` triggered a reclaim pass.
pub fn get_reclaim_launches_for_test() -> u64 {
    GLOBAL_METRICS.reclaim_launches.load(Ordering::Relaxed)
}

/// Simulate reclaim contention by holding or releasing the list for `in_num_bytes`.
pub fn hold_as_reclaim_for_test(in_num_bytes: usize, b_in_hold: bool) {
    let Some(source_index) = find_source(in_num_bytes) else {
        return;
    };
    let mut lists = match pool_lists().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(list) = lists.get_mut(source_index) {
        list.held_for_reclaim = b_in_hold;
        if b_in_hold {
            let drained = list.free_slots.len();
            let dropped_pages = drained / list.slots_per_page;
            list.free_slots.clear();
            list.carved_slots = list.carved_slots.saturating_sub(drained);
            let freed_bytes = (dropped_pages * list.slots_per_page * list.slot_bytes) as i64;
            list.pages_held_bytes = (list.pages_held_bytes - freed_bytes).max(0);
            GLOBAL_METRICS
                .page_bytes_held
                .fetch_sub(freed_bytes, Ordering::Relaxed);
        }
    }
}
