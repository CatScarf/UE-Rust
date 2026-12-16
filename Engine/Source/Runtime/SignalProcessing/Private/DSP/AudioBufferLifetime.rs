use crate::audio_buffer_row_pool::{self, ERowSource, FPooledRowBuffer};
use std::sync::atomic;
use std::sync::atomic::Ordering;

const UNBOUND_TABLE_ID: u64 = 0;
const INDEX_NONE: i32 = -1;
const POISON_BITS: u32 = 0x7FC0_DEAD;

static NEXT_TABLE_ID: atomic::AtomicU64 = atomic::AtomicU64::new(1);

static RESIDENT_BYTES: atomic::AtomicI64 = atomic::AtomicI64::new(0);
static PEAK_RESIDENT_BYTES: atomic::AtomicI64 = atomic::AtomicI64::new(0);
static PEAK_BOUND_BYTES: atomic::AtomicI64 = atomic::AtomicI64::new(0);
static PEAK_WINDOW: atomic::AtomicU32 = atomic::AtomicU32::new(0);
static NUM_ALLOCATIONS: atomic::AtomicU64 = atomic::AtomicU64::new(0);
static WARM_BYTES: atomic::AtomicI64 = atomic::AtomicI64::new(0);
static WARM_ROWS_CVAR: atomic::AtomicI32 = atomic::AtomicI32::new(1);
static POISON_RECYCLED_ROWS: atomic::AtomicBool = atomic::AtomicBool::new(false);

/// Allocation hooks and diagnostic counters mirroring `Audio::AudioBufferMemory`.
pub mod audio_buffer_memory {
    use super::*;

    /// Cached pool bucket handle returned by `get_row_source`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct FRowSource {
        pub index: Option<usize>,
    }

    /// Look up the pool source for rows of `in_num_bytes`.
    pub fn get_row_source(in_num_bytes: usize) -> FRowSource {
        FRowSource {
            index: audio_buffer_row_pool::find_source(in_num_bytes),
        }
    }

    /// Allocate row samples using pool or heap policy.
    pub fn malloc(in_num_bytes: usize) -> FPooledRowBuffer {
        let source = if audio_buffer_row_pool::is_row_pool_enabled() {
            ERowSource::Pool
        } else {
            ERowSource::Heap
        };
        audio_buffer_row_pool::allocate(in_num_bytes, source)
    }

    /// Allocate row samples from a previously resolved `FRowSource`.
    pub fn malloc_from_source(in_source: FRowSource, in_num_bytes: usize) -> FPooledRowBuffer {
        audio_buffer_row_pool::allocate_from_source(in_source.index, in_num_bytes)
    }

    /// Return row samples to the row pool or heap.
    pub fn free(buffer: FPooledRowBuffer) {
        audio_buffer_row_pool::free(buffer);
    }

    /// Configure whether block boundaries retain warm sample buffers for reuse.
    pub fn set_warm_rows(enabled: i32) {
        WARM_ROWS_CVAR.store(enabled, Ordering::Relaxed);
    }

    /// Configure NaN poisoning on recycled and uninitialized buffers.
    pub fn set_poison_recycled_rows(enabled: bool) {
        POISON_RECYCLED_ROWS.store(enabled, Ordering::Relaxed);
    }

    /// Return currently resident row bytes across all tables.
    pub fn get_resident_bytes() -> i64 {
        RESIDENT_BYTES.load(Ordering::Relaxed)
    }

    /// Return warm sample bytes cached across tables.
    pub fn get_warm_bytes() -> i64 {
        WARM_BYTES.load(Ordering::Relaxed)
    }

    /// Return cumulative fresh row allocations since process startup.
    pub fn get_num_allocations() -> u64 {
        NUM_ALLOCATIONS.load(Ordering::Relaxed)
    }

    /// Return peak resident bytes since the previous read and reset the window.
    pub fn consume_peak_resident_bytes() -> i64 {
        PEAK_RESIDENT_BYTES.swap(RESIDENT_BYTES.load(Ordering::Relaxed), Ordering::Relaxed)
    }

    /// Return the worst-case parallel peak bound since the previous read.
    pub fn consume_peak_resident_bound() -> i64 {
        PEAK_WINDOW.fetch_add(1, Ordering::Relaxed);
        PEAK_BOUND_BYTES.swap(RESIDENT_BYTES.load(Ordering::Relaxed), Ordering::Relaxed)
    }

    /// Consume pool shared list operation count.
    pub fn consume_pool_shared_ops() -> u64 {
        audio_buffer_row_pool::consume_shared_ops()
    }

    /// Consume pool heap fallback count.
    pub fn consume_pool_heap_fallbacks() -> u64 {
        audio_buffer_row_pool::consume_heap_fallbacks()
    }

    /// Consume pool lock wait count.
    pub fn consume_pool_lock_waits() -> u64 {
        audio_buffer_row_pool::consume_lock_waits()
    }

    /// Return page bytes retained by the shared row pool.
    pub fn get_pool_page_bytes() -> i64 {
        audio_buffer_row_pool::get_page_bytes_held()
    }

    /// Return bytes currently checked out from the row pool.
    pub fn get_pool_bytes_out() -> i64 {
        audio_buffer_row_pool::get_bytes_out()
    }

    /// Reclaim idle pooled pages immediately.
    pub fn reclaim_pool() -> i64 {
        audio_buffer_row_pool::reclaim()
    }

    /// Trigger a reclaim pass when due.
    pub fn reclaim_pool_if_due() {
        audio_buffer_row_pool::reclaim_if_due();
    }

    /// Hold a pool bucket in simulated reclaim state for tests.
    pub fn hold_pool_list_as_reclaim_for_test(in_num_bytes: usize, b_in_hold: bool) {
        audio_buffer_row_pool::hold_as_reclaim_for_test(in_num_bytes, b_in_hold);
    }

    /// Return the number of reclaim launches triggered for tests.
    pub fn get_pool_reclaim_launches_for_test() -> u64 {
        audio_buffer_row_pool::get_reclaim_launches_for_test()
    }
}

/// Publish local delta counters into process-wide atomic counters.
fn publish_row_counts(resident_delta: i64, num_allocations: i64, peak_delta: i64) {
    let before = if resident_delta != 0 {
        RESIDENT_BYTES.fetch_add(resident_delta, Ordering::Relaxed)
    } else {
        RESIDENT_BYTES.load(Ordering::Relaxed)
    };
    if num_allocations != 0 {
        NUM_ALLOCATIONS.fetch_add(num_allocations.max(0) as u64, Ordering::Relaxed);
    }
    let resident = before + peak_delta.max(resident_delta);
    let mut peak = PEAK_RESIDENT_BYTES.load(Ordering::Relaxed);
    while resident > peak
        && PEAK_RESIDENT_BYTES
            .compare_exchange_weak(peak, resident, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
    {
        peak = PEAK_RESIDENT_BYTES.load(Ordering::Relaxed);
    }
}

/// Custom owned buffer wrapper returning storage to `audio_buffer_memory::free` on drop.
#[derive(Debug)]
pub struct FAudioBufferSamples {
    inner: Option<FPooledRowBuffer>,
    num_frames: usize,
}

impl FAudioBufferSamples {
    /// Wrap a pooled allocation sized to `num_frames`.
    fn new(inner: FPooledRowBuffer, num_frames: usize) -> Self {
        Self {
            inner: Some(inner),
            num_frames,
        }
    }

    /// Borrow immutable audio sample frames.
    fn as_slice(&self) -> &[f32] {
        self.inner
            .as_ref()
            .map(|buf| &buf.samples[..self.num_frames.min(buf.samples.len())])
            .unwrap_or(&[])
    }

    /// Borrow mutable audio sample frames.
    fn as_mut_slice(&mut self) -> &mut [f32] {
        let len = self.num_frames;
        self.inner
            .as_mut()
            .map(|buf| {
                let valid = len.min(buf.samples.len());
                &mut buf.samples[..valid]
            })
            .unwrap_or(&mut [])
    }

    /// Release the buffer back to the row pool immediately.
    fn reset(&mut self) {
        if let Some(buffer) = self.inner.take() {
            audio_buffer_memory::free(buffer);
        }
        self.num_frames = 0;
    }
}

impl Drop for FAudioBufferSamples {
    /// Return any still-owned sample allocation when dropped.
    fn drop(&mut self) {
        self.reset();
    }
}

/// Selection policy when sweeping resident rows at block end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ERecycleRows {
    All,
    KeepRetained,
}

/// Sample initialization policy when materializing a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EAudioBufferInit {
    Zeroed,
    Uninitialized,
}

/// Weak generational handle identifying one buffer row inside an `FAudioBufferTable`.
#[derive(Debug, Default)]
pub struct FAudioBufferHandle {
    table_id: u64,
    row_index: i32,
    generation: i32,
    predicted_consumers: i32,
    retained: bool,
    owner_id: String,
}

impl FAudioBufferHandle {
    /// Create an unbound silent handle with no table association.
    pub fn new() -> Self {
        Self {
            table_id: UNBOUND_TABLE_ID,
            row_index: INDEX_NONE,
            generation: 0,
            predicted_consumers: 0,
            retained: false,
            owner_id: String::new(),
        }
    }

    /// Return whether this handle is associated with a table.
    pub fn is_bound(&self) -> bool {
        self.table_id != UNBOUND_TABLE_ID
    }

    /// Return the owning table identifier, or zero if unbound.
    pub fn get_table_id(&self) -> u64 {
        self.table_id
    }

    /// Return whether this handle currently references a materialized row index.
    pub fn has_row(&self) -> bool {
        self.row_index != INDEX_NONE
    }

    /// Return the configured predicted consumer count for this handle.
    pub fn get_predicted_consumers(&self) -> i32 {
        self.predicted_consumers
    }

    /// Return the owner label recorded when the handle was created.
    pub fn get_owner_id(&self) -> &str {
        &self.owner_id
    }
}

/// Per-row residency and reference tracking slot inside `FAudioBufferTable`.
#[derive(Debug)]
pub struct FAudioBufferRow {
    samples: Option<FAudioBufferSamples>,
    num_frames: i32,
    live_consumers: i32,
    share_count: i32,
    generation: i32,
    resident_slot: i32,
    owner_id: String,
}

impl Default for FAudioBufferRow {
    /// Construct an empty non-resident row at generation 1.
    fn default() -> Self {
        Self {
            samples: None,
            num_frames: 0,
            live_consumers: 0,
            share_count: 0,
            generation: 1,
            resident_slot: INDEX_NONE,
            owner_id: String::new(),
        }
    }
}

impl FAudioBufferRow {
    /// Borrow immutable samples for a resident row, or an empty slice otherwise.
    pub fn get_samples(&self) -> &[f32] {
        self.samples
            .as_ref()
            .map(FAudioBufferSamples::as_slice)
            .unwrap_or(&[])
    }

    /// Return whether sample storage is currently attached to this row.
    pub fn is_resident(&self) -> bool {
        self.samples.is_some()
    }

    /// Return the number of predicted consumers still remaining.
    pub fn get_live_consumers(&self) -> i32 {
        self.live_consumers
    }

    /// Return the count of handles sharing this row.
    pub fn get_share_count(&self) -> i32 {
        self.share_count
    }

    /// Return the slot generation counter.
    pub fn get_generation(&self) -> i32 {
        self.generation
    }

    /// Return the handle owner label that wrote this row.
    pub fn get_owner_id(&self) -> &str {
        &self.owner_id
    }
}

/// Generational pool table managing sparse per-block audio buffer lifetimes.
pub struct FAudioBufferTable {
    table_id: atomic::AtomicU64,
    num_frames: i32,
    owner: String,
    rows: Vec<FAudioBufferRow>,
    free_rows: Vec<i32>,
    resident_rows: Vec<i32>,
    retained_rows: Vec<bool>,
    poisoned_samples: Vec<FAudioBufferSamples>,
    poisoned_samples_before_last_sweep: Vec<FAudioBufferSamples>,
    peak_resident_rows: i32,
    num_clones: i32,
    initial_num_rows: i32,
    num_rows_materialized: i32,
    num_rows_reused: i32,
    warm_samples: Vec<FAudioBufferSamples>,
    num_blocks: i32,
    unpublished_resident_bytes: i64,
    published_warm_bytes: i64,
    unpublished_num_allocations: i64,
    unpublished_peak_bytes: i64,
    published_resident_bytes: i64,
    peak_window_start_bytes: i64,
    peak_window_rise: i64,
    peak_window_counted: i64,
    peak_window: u32,
    pub(crate) from_pool: bool,
}

impl FAudioBufferTable {
    /// Construct a standalone buffer table with `in_num_rows` slots of `in_num_frames`.
    pub fn new(in_num_rows: i32, in_num_frames: i32, in_owner: &str) -> Self {
        let mut table = Self {
            table_id: atomic::AtomicU64::new(UNBOUND_TABLE_ID),
            num_frames: 0,
            owner: String::new(),
            rows: Vec::new(),
            free_rows: Vec::new(),
            resident_rows: Vec::new(),
            retained_rows: Vec::new(),
            poisoned_samples: Vec::new(),
            poisoned_samples_before_last_sweep: Vec::new(),
            peak_resident_rows: 0,
            num_clones: 0,
            initial_num_rows: 0,
            num_rows_materialized: 0,
            num_rows_reused: 0,
            warm_samples: Vec::new(),
            num_blocks: 0,
            unpublished_resident_bytes: 0,
            published_warm_bytes: 0,
            unpublished_num_allocations: 0,
            unpublished_peak_bytes: 0,
            published_resident_bytes: 0,
            peak_window_start_bytes: 0,
            peak_window_rise: 0,
            peak_window_counted: 0,
            peak_window: 0,
            from_pool: false,
        };
        table.reinitialize(in_num_rows, in_num_frames, in_owner);
        table
    }

    /// Re-arm the table with a fresh monotonic identifier and reset metrics.
    pub(crate) fn reinitialize(&mut self, in_num_rows: i32, in_num_frames: i32, in_owner: &str) {
        assert!(in_num_rows >= 0, "Row count must be non-negative");
        assert!(in_num_frames > 0, "Frame count must be positive");
        assert!(
            self.resident_rows.is_empty(),
            "Resident rows must be empty before reinitialization"
        );
        self.warm_samples.clear();
        self.publish_counters();
        self.num_frames = in_num_frames;
        self.owner = in_owner.to_string();
        self.initial_num_rows = in_num_rows;
        self.peak_resident_rows = 0;
        self.num_clones = 0;
        self.num_rows_materialized = 0;
        self.num_rows_reused = 0;
        self.num_blocks = 0;
        self.release_poisoned_samples();
        let count = in_num_rows as usize;
        self.rows = (0..count).map(|_| FAudioBufferRow::default()).collect();
        self.retained_rows = vec![false; count];
        self.free_rows = (0..in_num_rows).rev().collect();
        self.resident_rows.reserve(count);
        let id = NEXT_TABLE_ID.fetch_add(1, Ordering::Relaxed);
        self.table_id.store(id, Ordering::Release);
    }

    /// Mint a weak handle bound to this table with predicted consumer count.
    pub fn create_handle(
        &self,
        in_predicted_consumers: i32,
        in_owner_id: &str,
    ) -> FAudioBufferHandle {
        assert!(
            in_predicted_consumers >= 0,
            "Predicted consumers must be >= 0"
        );
        FAudioBufferHandle {
            table_id: self.get_table_id(),
            row_index: INDEX_NONE,
            generation: 0,
            predicted_consumers: in_predicted_consumers,
            retained: false,
            owner_id: in_owner_id.to_string(),
        }
    }

    /// Update a handle's predicted consumer count for future materializations.
    pub fn set_predicted_consumers(
        in_out_handle: &mut FAudioBufferHandle,
        in_predicted_consumers: i32,
    ) {
        in_out_handle.predicted_consumers = in_predicted_consumers;
    }

    /// Materialize or borrow a mutable writable view for `in_out_handle`.
    pub fn get_or_create_view(
        &mut self,
        in_out_handle: &mut FAudioBufferHandle,
        in_init: EAudioBufferInit,
    ) -> &mut [f32] {
        if !self.is_active() || !self.owns_handle(in_out_handle) {
            return &mut [];
        }
        if let Some(row_index) = self.live_row_index(in_out_handle) {
            if self.rows[row_index].share_count > 1 {
                return self.clone_for_write(in_out_handle);
            }
            return self.rows[row_index]
                .samples
                .as_mut()
                .map(FAudioBufferSamples::as_mut_slice)
                .unwrap_or(&mut []);
        }
        let row_index = self.allocate_row(in_init);
        let row = &mut self.rows[row_index];
        row.share_count = 1;
        row.live_consumers = in_out_handle.predicted_consumers;
        row.owner_id = in_out_handle.owner_id.clone();
        in_out_handle.row_index = row_index as i32;
        in_out_handle.generation = row.generation;
        self.mark_row_if_retained(in_out_handle);
        self.rows[row_index]
            .samples
            .as_mut()
            .map(FAudioBufferSamples::as_mut_slice)
            .unwrap_or(&mut [])
    }

    /// Borrow a read-only view of the handle's buffer, or an empty slice if silent.
    pub fn get_view(&self, in_handle: &FAudioBufferHandle) -> &[f32] {
        self.find_live_row(in_handle)
            .map(FAudioBufferRow::get_samples)
            .unwrap_or(&[])
    }

    /// Share `in_source`'s live row with `in_out_destination`.
    pub fn forward(
        &mut self,
        in_source: &FAudioBufferHandle,
        in_out_destination: &mut FAudioBufferHandle,
    ) {
        if !self.owns_handle(in_source) || !self.owns_handle(in_out_destination) {
            return;
        }
        self.release(in_out_destination);
        let Some(source_idx) = self.live_row_index(in_source) else {
            return;
        };
        let row = &mut self.rows[source_idx];
        row.share_count += 1;
        row.live_consumers += in_out_destination.predicted_consumers;
        in_out_destination.row_index = in_source.row_index;
        in_out_destination.generation = in_source.generation;
        self.mark_row_if_retained(in_out_destination);
    }

    /// Return whether `in_handle` is uniquely owned with one remaining consumer.
    pub fn can_claim(&self, in_handle: &FAudioBufferHandle) -> bool {
        self.find_live_row(in_handle)
            .is_some_and(|row| row.share_count == 1 && row.live_consumers == 1)
    }

    /// Transfer ownership of an exclusively claimable row to `in_out_destination`.
    pub fn claim(
        &mut self,
        in_out_source: &mut FAudioBufferHandle,
        in_out_destination: &mut FAudioBufferHandle,
    ) {
        if !self.owns_handle(in_out_source)
            || !self.owns_handle(in_out_destination)
            || !self.can_claim(in_out_source)
        {
            return;
        }
        self.release(in_out_destination);
        let Some(row_index) = self.live_row_index(in_out_source) else {
            return;
        };
        let row = &mut self.rows[row_index];
        row.live_consumers = in_out_destination.predicted_consumers;
        row.owner_id = in_out_destination.owner_id.clone();
        in_out_destination.row_index = in_out_source.row_index;
        in_out_destination.generation = in_out_source.generation;
        self.mark_row_if_retained(in_out_destination);
        in_out_source.row_index = INDEX_NONE;
        in_out_source.generation = 0;
    }

    /// Release `in_out_handle`'s reference to its row and recycle when share count reaches zero.
    pub fn release(&mut self, in_out_handle: &mut FAudioBufferHandle) {
        if in_out_handle.is_bound() && !self.owns_handle(in_out_handle) {
            return;
        }
        let live = self.live_row_index(in_out_handle);
        in_out_handle.row_index = INDEX_NONE;
        in_out_handle.generation = 0;
        let Some(row_index) = live else {
            return;
        };
        self.rows[row_index].share_count -= 1;
        if self.rows[row_index].share_count <= 0 {
            self.recycle_row(row_index as i32, None);
        }
    }

    /// Decrement tracked consumer count and recycle when the final consumer finishes.
    pub fn notify_consumer_finished(&mut self, in_handle: &FAudioBufferHandle) {
        if in_handle.get_predicted_consumers() == 0 {
            return;
        }
        let Some(row_index) = self.live_row_index(in_handle) else {
            return;
        };
        self.rows[row_index].live_consumers -= 1;
        if self.rows[row_index].live_consumers <= 0 {
            self.recycle_row(in_handle.row_index, None);
        }
    }

    /// Sweep resident rows at block boundaries or reclaim non-retained rows mid-block.
    pub fn recycle_all_rows(&mut self, in_recycle: ERecycleRows) {
        if in_recycle == ERecycleRows::KeepRetained {
            self.warm_samples.clear();
            self.recycle_unretained_rows();
            return;
        }
        std::mem::swap(
            &mut self.poisoned_samples_before_last_sweep,
            &mut self.poisoned_samples,
        );
        self.poisoned_samples.clear();
        self.warm_samples.clear();
        let keep_warm = WARM_ROWS_CVAR.load(Ordering::Relaxed) != 0
            && !POISON_RECYCLED_ROWS.load(Ordering::Relaxed);
        if keep_warm {
            self.warm_samples.reserve(self.resident_rows.len());
            while let Some(&row_index) = self.resident_rows.last() {
                let mut kept = None;
                self.recycle_row(row_index, Some(&mut kept));
                if let Some(samples) = kept {
                    self.warm_samples.push(samples);
                }
            }
        } else {
            self.release_all_row_samples();
        }
        self.num_blocks += 1;
        self.publish_counters();
    }

    /// Recycle every resident row and discard kept warm buffers immediately.
    pub fn release_all_rows(&mut self) {
        self.release_all_row_samples();
        self.publish_counters();
    }

    /// Discard unused warm sample buffers kept from the last block boundary.
    pub fn release_warm_rows(&mut self) {
        self.warm_samples.clear();
        self.publish_counters();
    }

    /// Mark or clear retention on a handle across `KeepRetained` sweeps.
    pub fn set_retained(&mut self, in_out_handle: &mut FAudioBufferHandle, b_in_retained: bool) {
        in_out_handle.retained = b_in_retained;
        if b_in_retained && self.find_live_row(in_out_handle).is_some() {
            self.mark_row_if_retained(in_out_handle);
        }
    }

    /// Flush table-local allocation and residency counters into global metrics.
    pub fn publish_counters(&mut self) {
        publish_row_counts(
            self.unpublished_resident_bytes,
            self.unpublished_num_allocations,
            self.unpublished_peak_bytes,
        );
        let window = PEAK_WINDOW.load(Ordering::Relaxed);
        if window != self.peak_window {
            self.peak_window = window;
            self.peak_window_start_bytes = self.published_resident_bytes;
            self.peak_window_rise = 0;
            self.peak_window_counted = 0;
        }
        let rise = self.published_resident_bytes - self.peak_window_start_bytes
            + self
                .unpublished_peak_bytes
                .max(self.unpublished_resident_bytes);
        self.peak_window_rise = self.peak_window_rise.max(rise);
        if self.peak_window_rise > self.peak_window_counted {
            PEAK_BOUND_BYTES.fetch_add(
                self.peak_window_rise - self.peak_window_counted,
                Ordering::Relaxed,
            );
            self.peak_window_counted = self.peak_window_rise;
        }
        self.published_resident_bytes += self.unpublished_resident_bytes;
        let warm_bytes = self.warm_samples.len() as i64 * self.get_row_bytes() as i64;
        if warm_bytes != self.published_warm_bytes {
            WARM_BYTES.fetch_add(warm_bytes - self.published_warm_bytes, Ordering::Relaxed);
            self.published_warm_bytes = warm_bytes;
        }
        self.unpublished_resident_bytes = 0;
        self.unpublished_peak_bytes = 0;
        self.unpublished_num_allocations = 0;
    }

    /// Return whether `in_handle` currently maps to a resident row.
    pub fn is_resident(&self, in_handle: &FAudioBufferHandle) -> bool {
        self.find_live_row(in_handle)
            .is_some_and(FAudioBufferRow::is_resident)
    }

    /// Return whether a handle bound to this table points at a recycled generation.
    pub fn is_stale(&self, in_handle: &FAudioBufferHandle) -> bool {
        if !self.owns_handle(in_handle) || !in_handle.has_row() {
            return false;
        }
        self.rows
            .get(in_handle.row_index as usize)
            .is_some_and(|row| row.generation != in_handle.generation)
    }

    /// Return whether `in_handle` belongs to this active table instance.
    pub fn owns_handle(&self, in_handle: &FAudioBufferHandle) -> bool {
        in_handle.is_bound() && in_handle.table_id == self.get_table_id()
    }

    /// Return remaining live consumer count for `in_handle`, or zero if absent.
    pub fn get_live_consumers(&self, in_handle: &FAudioBufferHandle) -> i32 {
        self.find_live_row(in_handle)
            .map(FAudioBufferRow::get_live_consumers)
            .unwrap_or(0)
    }

    /// Return handle share count for `in_handle`, or zero if absent.
    pub fn get_share_count(&self, in_handle: &FAudioBufferHandle) -> i32 {
        self.find_live_row(in_handle)
            .map(FAudioBufferRow::get_share_count)
            .unwrap_or(0)
    }

    /// Return this table's active monotonic identifier, or zero once returned.
    pub fn get_table_id(&self) -> u64 {
        self.table_id.load(Ordering::Acquire)
    }

    /// Return the diagnostic owner name passed at construction.
    pub fn get_owner(&self) -> &str {
        &self.owner
    }

    /// Return whether the table is active and able to issue/serve handles.
    pub fn is_active(&self) -> bool {
        self.get_table_id() != UNBOUND_TABLE_ID
    }

    /// Return frames per row.
    pub fn get_num_frames(&self) -> i32 {
        self.num_frames
    }

    /// Return total allocated row metadata slots.
    pub fn get_num_rows(&self) -> i32 {
        self.rows.len() as i32
    }

    /// Return currently resident row count.
    pub fn get_num_resident_rows(&self) -> i32 {
        self.resident_rows.len() as i32
    }

    /// Return warm sample block count queued for reuse.
    pub fn get_num_warm_rows(&self) -> i32 {
        self.warm_samples.len() as i32
    }

    /// Return count of materializations satisfied by warm sample reuse.
    pub fn get_num_rows_reused(&self) -> i32 {
        self.num_rows_reused
    }

    /// Return peak concurrent resident row count seen by this table.
    pub fn get_peak_resident_rows(&self) -> i32 {
        self.peak_resident_rows
    }

    /// Return write-triggered clone count.
    pub fn get_num_clones(&self) -> i32 {
        self.num_clones
    }

    /// Return total fresh row materializations.
    pub fn get_num_rows_materialized(&self) -> i32 {
        self.num_rows_materialized
    }

    /// Return completed block-boundary sweep count.
    pub fn get_num_blocks(&self) -> i32 {
        self.num_blocks
    }

    /// Return rows added beyond the initial capacity estimate.
    pub fn get_num_rows_grown(&self) -> i32 {
        self.rows.len() as i32 - self.initial_num_rows
    }

    /// Borrow diagnostics row slot by index.
    pub fn get_row(&self, in_row_index: i32) -> &FAudioBufferRow {
        &self.rows[in_row_index as usize]
    }

    /// Invalidate table identifier for pool return.
    pub(crate) fn clear_table_id(&self) {
        self.table_id.store(UNBOUND_TABLE_ID, Ordering::Release);
    }

    /// Drop kept poisoned buffers immediately.
    pub(crate) fn release_poisoned_samples(&mut self) {
        self.poisoned_samples.clear();
        self.poisoned_samples_before_last_sweep.clear();
    }

    /// Release all resident rows and warm sample blocks back to the pool.
    pub(crate) fn release_all_row_samples(&mut self) {
        while let Some(&row_index) = self.resident_rows.last() {
            self.recycle_row(row_index, None);
        }
        self.warm_samples.clear();
    }

    /// Resolve a live row index if the handle belongs to this table and generation matches.
    fn live_row_index(&self, in_handle: &FAudioBufferHandle) -> Option<usize> {
        if !in_handle.is_bound() || !in_handle.has_row() || !self.owns_handle(in_handle) {
            return None;
        }
        let idx = in_handle.row_index as usize;
        self.rows
            .get(idx)
            .filter(|row| row.generation == in_handle.generation)
            .map(|_| idx)
    }

    /// Resolve an immutable live row reference.
    fn find_live_row(&self, in_handle: &FAudioBufferHandle) -> Option<&FAudioBufferRow> {
        self.live_row_index(in_handle).map(|idx| &self.rows[idx])
    }

    /// Clone a shared row on write so other holders remain unaffected.
    fn clone_for_write(&mut self, in_out_handle: &mut FAudioBufferHandle) -> &mut [f32] {
        let source_index = in_out_handle.row_index as usize;
        let clone_index = self.allocate_row(EAudioBufferInit::Uninitialized);
        let frames = self.num_frames.max(0) as usize;
        if let Some((src_samples, dst_samples)) =
            pair_row_samples_mut(&mut self.rows, source_index, clone_index, frames)
        {
            dst_samples.copy_from_slice(src_samples);
        }
        self.rows[source_index].share_count -= 1;
        let clone_gen = {
            let clone_row = &mut self.rows[clone_index];
            clone_row.share_count = 1;
            clone_row.live_consumers = in_out_handle.predicted_consumers;
            clone_row.owner_id = in_out_handle.owner_id.clone();
            clone_row.generation
        };
        in_out_handle.row_index = clone_index as i32;
        in_out_handle.generation = clone_gen;
        self.mark_row_if_retained(in_out_handle);
        self.num_clones += 1;
        self.rows[clone_index]
            .samples
            .as_mut()
            .map(FAudioBufferSamples::as_mut_slice)
            .unwrap_or(&mut [])
    }

    /// Allocate or reuse sample storage into a free row slot.
    fn allocate_row(&mut self, in_init: EAudioBufferInit) -> usize {
        let num_bytes = self.get_row_bytes();
        let (mut samples, reused) = match self.warm_samples.pop() {
            Some(warm) => (warm, true),
            None => (
                FAudioBufferSamples::new(
                    audio_buffer_memory::malloc(num_bytes),
                    self.num_frames as usize,
                ),
                false,
            ),
        };
        self.unpublished_resident_bytes += num_bytes as i64;
        self.unpublished_peak_bytes = self
            .unpublished_peak_bytes
            .max(self.unpublished_resident_bytes);
        if !reused {
            self.unpublished_num_allocations += 1;
        }
        match in_init {
            EAudioBufferInit::Zeroed => samples.as_mut_slice().fill(0.0),
            EAudioBufferInit::Uninitialized if POISON_RECYCLED_ROWS.load(Ordering::Relaxed) => {
                samples.as_mut_slice().fill(f32::from_bits(POISON_BITS));
            }
            EAudioBufferInit::Uninitialized => {}
        }
        let row_index = self.take_free_row();
        self.rows[row_index].samples = Some(samples);
        self.rows[row_index].num_frames = self.num_frames;
        if reused {
            self.num_rows_reused += 1;
        } else {
            self.num_rows_materialized += 1;
        }
        let resident_slot = self.resident_rows.len() as i32;
        self.resident_rows.push(row_index as i32);
        self.rows[row_index].resident_slot = resident_slot;
        self.peak_resident_rows = self.peak_resident_rows.max(self.resident_rows.len() as i32);
        row_index
    }

    /// Pop a free row index or append a new metadata slot.
    fn take_free_row(&mut self) -> usize {
        if let Some(index) = self.free_rows.pop() {
            return index as usize;
        }
        let index = self.rows.len();
        self.rows.push(FAudioBufferRow::default());
        index
    }

    /// Recycle a resident row slot, optionally preserving its sample allocation.
    fn recycle_row(
        &mut self,
        in_row_index: i32,
        out_kept: Option<&mut Option<FAudioBufferSamples>>,
    ) {
        let idx = in_row_index as usize;
        let mut removed = self.rows[idx].samples.take();
        if let Some(samples) = removed.as_mut()
            && POISON_RECYCLED_ROWS.load(Ordering::Relaxed)
        {
            samples.as_mut_slice().fill(f32::from_bits(POISON_BITS));
            if out_kept.is_none()
                && let Some(taken) = removed.take()
            {
                self.poisoned_samples.push(taken);
            }
        }
        if let Some(slot) = out_kept {
            *slot = removed;
        }
        self.unpublished_resident_bytes -= self.get_row_bytes() as i64;
        self.rows[idx].num_frames = 0;
        let vacated = self.rows[idx].resident_slot as usize;
        self.resident_rows.swap_remove(vacated);
        if vacated < self.resident_rows.len() {
            let moved_row = self.resident_rows[vacated] as usize;
            self.rows[moved_row].resident_slot = vacated as i32;
        }
        self.rows[idx].resident_slot = INDEX_NONE;
        self.rows[idx].live_consumers = 0;
        self.rows[idx].share_count = 0;
        self.rows[idx].owner_id.clear();
        if idx < self.retained_rows.len() {
            self.retained_rows[idx] = false;
        }
        self.rows[idx].generation += 1;
        self.free_rows.push(in_row_index);
    }

    /// Recycle every resident row that is not currently marked retained.
    fn recycle_unretained_rows(&mut self) {
        let mut slot = self.resident_rows.len();
        while slot > 0 {
            slot -= 1;
            let row_index = self.resident_rows[slot];
            let retained = self
                .retained_rows
                .get(row_index as usize)
                .copied()
                .unwrap_or(false);
            if !retained {
                self.recycle_row(row_index, None);
            }
        }
    }

    /// Record row retention bit if the bound handle is marked retained.
    fn mark_row_if_retained(&mut self, in_handle: &FAudioBufferHandle) {
        if !in_handle.retained || in_handle.row_index < 0 {
            return;
        }
        let idx = in_handle.row_index as usize;
        if self.retained_rows.len() <= idx {
            self.retained_rows.resize(self.rows.len(), false);
        }
        self.retained_rows[idx] = true;
    }

    /// Return byte size of one row's sample buffer.
    fn get_row_bytes(&self) -> usize {
        self.num_frames.max(0) as usize * std::mem::size_of::<f32>()
    }
}

impl Drop for FAudioBufferTable {
    /// Publish final delta counters and release resident samples cleanly.
    fn drop(&mut self) {
        self.unpublished_resident_bytes -=
            self.resident_rows.len() as i64 * self.get_row_bytes() as i64;
        self.warm_samples.clear();
        self.publish_counters();
    }
}

/// Disjoint-borrow helper splitting source and clone row slices cleanly.
fn pair_row_samples_mut(
    rows: &mut [FAudioBufferRow],
    source_idx: usize,
    clone_idx: usize,
    frames: usize,
) -> Option<(&[f32], &mut [f32])> {
    if source_idx == clone_idx || source_idx >= rows.len() || clone_idx >= rows.len() {
        return None;
    }
    if source_idx < clone_idx {
        let (left, right) = rows.split_at_mut(clone_idx);
        let src = &left[source_idx].get_samples()[..frames];
        let dst = right[0]
            .samples
            .as_mut()
            .map(FAudioBufferSamples::as_mut_slice)?;
        Some((src, &mut dst[..frames]))
    } else {
        let (left, right) = rows.split_at_mut(source_idx);
        let src = &right[0].get_samples()[..frames];
        let dst = left[clone_idx]
            .samples
            .as_mut()
            .map(FAudioBufferSamples::as_mut_slice)?;
        Some((src, &mut dst[..frames]))
    }
}
