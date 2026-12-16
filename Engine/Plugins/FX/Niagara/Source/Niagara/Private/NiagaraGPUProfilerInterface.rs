use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

/// GPU dispatch event descriptor matching `FNiagaraGpuProfileEvent`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuProfileEvent {
    pub unique_instance: bool,
    pub owner_component_id: Option<u64>,
    pub owner_emitter_id: Option<u64>,
    pub stage_name: String,
}

impl FNiagaraGpuProfileEvent {
    /// Construct a simulation stage dispatch event matching `FNiagaraGpuProfileEvent`.
    pub fn for_sim_stage(
        owner_component_id: Option<u64>,
        owner_emitter_id: Option<u64>,
        stage_name: impl Into<String>,
        set_data_to_render: bool,
        first_instance_data: bool,
    ) -> Self {
        Self {
            unique_instance: set_data_to_render && first_instance_data,
            owner_component_id,
            owner_emitter_id,
            stage_name: stage_name.into(),
        }
    }

    /// Construct a custom stage dispatch event (`bUniqueInstance = false`).
    pub fn for_custom_stage(
        owner_component_id: Option<u64>,
        owner_emitter_id: Option<u64>,
        custom_stage_name: impl Into<String>,
    ) -> Self {
        Self {
            unique_instance: false,
            owner_component_id,
            owner_emitter_id,
            stage_name: custom_stage_name.into(),
        }
    }

    /// Construct a stateless GPU dispatch event (`StageName = "Stateless"`).
    pub fn for_stateless(owner_component_id: Option<u64>, unique_instance: bool) -> Self {
        Self {
            unique_instance,
            owner_component_id,
            owner_emitter_id: None,
            stage_name: "Stateless".to_string(),
        }
    }
}

/// Completed per-dispatch GPU timing entry matching `FNiagaraGpuFrameResults::FDispatchResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuDispatchResult {
    pub unique_instance: bool,
    pub owner_component_id: Option<u64>,
    pub owner_emitter_id: Option<u64>,
    pub stage_name: String,
    pub duration_microseconds: u64,
}

/// Aggregated GPU profiling results for one completed frame matching `FNiagaraGpuFrameResults`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuFrameResults {
    pub owner_context: usize,
    pub total_dispatches: u32,
    pub total_duration_microseconds: u64,
    pub dispatch_results: Vec<FNiagaraGpuDispatchResult>,
}

/// Aggregated per-component GPU particle perf stats matching `SetResultsForParticlePerfStats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuComponentPerfStats {
    pub num_instances: u64,
    pub total_microseconds: u64,
}

/// Aggregated per-emitter editor GPU stage timings matching `SetResultsForEditorStats`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuEmitterEditorStats {
    pub stage_microseconds: BTreeMap<String, u64>,
}

/// Subscriber handle tracking active GPU profiler readers matching `FNiagaraGpuProfilerListener`.
#[derive(Debug)]
pub struct FNiagaraGpuProfilerListener {
    enabled: bool,
    reader_counter: Arc<AtomicI32>,
    received_frames: Vec<Arc<FNiagaraGpuFrameResults>>,
}

impl FNiagaraGpuProfilerListener {
    /// Create a disabled listener attached to `reader_counter`.
    pub fn new(reader_counter: Arc<AtomicI32>) -> Self {
        Self {
            enabled: false,
            reader_counter,
            received_frames: Vec::new(),
        }
    }

    /// Enable or disable this listener, updating the shared reader count (`SetEnabled`).
    pub fn set_enabled(&mut self, in_enabled: bool) {
        if self.enabled != in_enabled {
            self.enabled = in_enabled;
            self.reader_counter
                .fetch_add(if self.enabled { 1 } else { -1 }, Ordering::SeqCst);
        }
    }

    /// Return whether this listener is currently enabled.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Deliver frame results to this listener if enabled.
    pub fn push_frame_results(&mut self, results: Arc<FNiagaraGpuFrameResults>) {
        if self.enabled {
            self.received_frames.push(results);
        }
    }

    /// Drain all received frame result snapshots.
    pub fn drain_results(&mut self) -> Vec<Arc<FNiagaraGpuFrameResults>> {
        std::mem::take(&mut self.received_frames)
    }
}

impl Drop for FNiagaraGpuProfilerListener {
    /// Decrement shared reader count when dropped matching `~FNiagaraGpuProfilerListener`.
    fn drop(&mut self) {
        self.set_enabled(false);
    }
}

/// Shared profiler bus accumulating particle perf and editor stage stats (`FNiagaraGPUProfilerInterface`).
#[derive(Debug)]
pub struct FNiagaraGpuProfilerInterface {
    pub num_readers: Arc<AtomicI32>,
    pub component_perf_stats: BTreeMap<u64, FNiagaraGpuComponentPerfStats>,
    pub emitter_editor_stats: BTreeMap<u64, FNiagaraGpuEmitterEditorStats>,
    pub posted_frames: Vec<Arc<FNiagaraGpuFrameResults>>,
}

impl Default for FNiagaraGpuProfilerInterface {
    /// Construct a profiler interface with zero active readers.
    fn default() -> Self {
        Self {
            num_readers: Arc::new(AtomicI32::new(0)),
            component_perf_stats: BTreeMap::new(),
            emitter_editor_stats: BTreeMap::new(),
            posted_frames: Vec::new(),
        }
    }
}

impl FNiagaraGpuProfilerInterface {
    /// Create a new listener bound to this interface's atomic reader counter.
    pub fn create_listener(&self) -> FNiagaraGpuProfilerListener {
        FNiagaraGpuProfilerListener::new(Arc::clone(&self.num_readers))
    }

    /// Return current number of enabled profiler listeners.
    pub fn active_reader_count(&self) -> i32 {
        self.num_readers.load(Ordering::SeqCst)
    }

    /// Post completed frame results and fold into perf and editor stats (`PostResults`).
    pub fn post_results(&mut self, frame_results: Arc<FNiagaraGpuFrameResults>) {
        for r in &frame_results.dispatch_results {
            if let Some(comp_id) = r.owner_component_id {
                let entry = self.component_perf_stats.entry(comp_id).or_default();
                if r.unique_instance {
                    entry.num_instances += 1;
                }
                entry.total_microseconds += r.duration_microseconds;
            }
            if let Some(emitter_id) = r.owner_emitter_id {
                let stat_name = format!("GPU_Stage_{}", r.stage_name);
                *self
                    .emitter_editor_stats
                    .entry(emitter_id)
                    .or_default()
                    .stage_microseconds
                    .entry(stat_name)
                    .or_insert(0) += r.duration_microseconds;
            }
        }
        self.posted_frames.push(frame_results);
    }
}
