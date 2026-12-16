use std::sync::Arc;

use crate::niagara_gpu_profiler_interface::{
    FNiagaraGpuDispatchResult, FNiagaraGpuFrameResults, FNiagaraGpuProfileEvent,
    FNiagaraGpuProfilerInterface,
};

/// Ring buffer frame depth matching `FNiagaraGPUProfiler::NumBufferFrames`.
pub const NIAGARA_GPU_PROFILER_BUFFER_FRAMES: usize = 5;

/// Allocated start/end GPU timestamp query handles matching `FNiagaraGpuDispatchQueries`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuDispatchQueries {
    pub start_query_id: Option<u64>,
    pub end_query_id: Option<u64>,
}

/// Active dispatch timing pair inside a buffered GPU frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FGpuDispatchTimer {
    pub event: FNiagaraGpuProfileEvent,
    pub start_query_id: u64,
    pub end_query_id: Option<u64>,
}

/// One ring-buffered GPU profiling frame slot.
#[derive(Clone, Debug, Default)]
pub struct FGpuFrameData {
    pub end_query_id: Option<u64>,
    pub dispatch_timers: Vec<FGpuDispatchTimer>,
}

/// Ring-buffered GPU timestamp profiler matching UE `FNiagaraGPUProfiler`.
#[derive(Debug)]
pub struct FNiagaraGpuProfiler {
    pub owner_context: usize,
    pub enabled: bool,
    pub detailed_csv_stats: bool,
    pub insights_trace_active: bool,
    pub gpu_frames: [FGpuFrameData; NIAGARA_GPU_PROFILER_BUFFER_FRAMES],
    pub current_read_frame: usize,
    pub current_write_frame: usize,
    pub active_write_frame_idx: Option<usize>,
    pub active_query_index: Option<usize>,
    pub next_query_id: u64,
}

impl FNiagaraGpuProfiler {
    /// Construct a GPU profiler bound to `owner_context`.
    pub fn new(owner_context: usize) -> Self {
        Self {
            owner_context,
            enabled: true,
            detailed_csv_stats: false,
            insights_trace_active: false,
            gpu_frames: std::array::from_fn(|_| FGpuFrameData::default()),
            current_read_frame: 0,
            current_write_frame: 0,
            active_write_frame_idx: None,
            active_query_index: None,
            next_query_id: 1,
        }
    }

    /// Process completed frames and open a new write frame if profiling is active (`BeginFrame`).
    pub fn begin_frame<F>(
        &mut self,
        profiler_interface: &mut FNiagaraGpuProfilerInterface,
        mut read_query_us: F,
    ) -> usize
    where
        F: FnMut(u64) -> Option<u64>,
    {
        let mut processed = 0usize;
        while self.current_read_frame != self.current_write_frame {
            if !self.process_frame(
                self.current_read_frame,
                profiler_interface,
                &mut read_query_us,
            ) {
                break;
            }
            self.current_read_frame =
                (self.current_read_frame + 1) % NIAGARA_GPU_PROFILER_BUFFER_FRAMES;
            processed += 1;
        }

        let has_consumers = profiler_interface.active_reader_count() > 0
            || self.detailed_csv_stats
            || self.insights_trace_active;
        if !self.enabled || !has_consumers {
            self.active_write_frame_idx = None;
            return processed;
        }

        let next_write = (self.current_write_frame + 1) % NIAGARA_GPU_PROFILER_BUFFER_FRAMES;
        if next_write != self.current_read_frame {
            self.active_write_frame_idx = Some(self.current_write_frame);
        } else {
            self.active_write_frame_idx = None;
        }
        processed
    }

    /// Close active write frame with an end-of-frame marker query (`EndFrame`).
    pub fn end_frame(&mut self) -> Option<u64> {
        let idx = self.active_write_frame_idx.take()?;
        let end_q = self.alloc_query_id();
        self.gpu_frames[idx].end_query_id = Some(end_q);
        self.current_write_frame =
            (self.current_write_frame + 1) % NIAGARA_GPU_PROFILER_BUFFER_FRAMES;
        Some(end_q)
    }

    /// Allocate a start/end query pair for an asynchronous compute dispatch (`AllocateDispatchQueries`).
    pub fn allocate_dispatch_queries(
        &mut self,
        event: FNiagaraGpuProfileEvent,
    ) -> FNiagaraGpuDispatchQueries {
        let Some(idx) = self.active_write_frame_idx else {
            return FNiagaraGpuDispatchQueries::default();
        };
        let start_q = self.alloc_query_id();
        let end_q = self.alloc_query_id();
        self.gpu_frames[idx]
            .dispatch_timers
            .push(FGpuDispatchTimer {
                event,
                start_query_id: start_q,
                end_query_id: Some(end_q),
            });
        FNiagaraGpuDispatchQueries {
            start_query_id: Some(start_q),
            end_query_id: Some(end_q),
        }
    }

    /// Begin a scoped GPU dispatch timing query matching `BeginDispatch`.
    pub fn begin_dispatch(&mut self, event: FNiagaraGpuProfileEvent) -> Option<u64> {
        let idx = self.active_write_frame_idx?;
        if self.active_query_index.is_some() {
            return None;
        }
        let start_q = self.alloc_query_id();
        let timer_idx = self.gpu_frames[idx].dispatch_timers.len();
        self.gpu_frames[idx]
            .dispatch_timers
            .push(FGpuDispatchTimer {
                event,
                start_query_id: start_q,
                end_query_id: None,
            });
        self.active_query_index = Some(timer_idx);
        Some(start_q)
    }

    /// End the active scoped GPU dispatch timing query matching `EndDispatch`.
    pub fn end_dispatch(&mut self) -> Option<u64> {
        let idx = self.active_write_frame_idx?;
        let timer_idx = self.active_query_index.take()?;
        let end_q = self.alloc_query_id();
        if let Some(timer) = self.gpu_frames[idx].dispatch_timers.get_mut(timer_idx) {
            timer.end_query_id = Some(end_q);
            return Some(end_q);
        }
        None
    }

    /// Read back a finished frame and post aggregated results (`ProcessFrame`).
    fn process_frame<F>(
        &mut self,
        frame_idx: usize,
        profiler_interface: &mut FNiagaraGpuProfilerInterface,
        read_query_us: &mut F,
    ) -> bool
    where
        F: FnMut(u64) -> Option<u64>,
    {
        let Some(end_query_id) = self.gpu_frames[frame_idx].end_query_id else {
            return false;
        };
        if read_query_us(end_query_id).is_none() {
            return false;
        }
        self.gpu_frames[frame_idx].end_query_id = None;
        let timers = std::mem::take(&mut self.gpu_frames[frame_idx].dispatch_timers);
        let mut results = FNiagaraGpuFrameResults {
            owner_context: self.owner_context,
            total_dispatches: 0,
            total_duration_microseconds: 0,
            dispatch_results: Vec::with_capacity(timers.len()),
        };

        for timer in timers {
            let start_us = read_query_us(timer.start_query_id).unwrap_or(0);
            let end_us = timer
                .end_query_id
                .and_then(&mut *read_query_us)
                .unwrap_or(start_us);
            let dur = end_us.saturating_sub(start_us);
            results.total_dispatches += 1;
            results.total_duration_microseconds += dur;
            results.dispatch_results.push(FNiagaraGpuDispatchResult {
                unique_instance: timer.event.unique_instance,
                owner_component_id: timer.event.owner_component_id,
                owner_emitter_id: timer.event.owner_emitter_id,
                stage_name: timer.event.stage_name,
                duration_microseconds: dur,
            });
        }
        profiler_interface.post_results(Arc::new(results));
        true
    }

    /// Allocate the next monotonic timestamp query identifier.
    fn alloc_query_id(&mut self) -> u64 {
        let id = self.next_query_id;
        self.next_query_id += 1;
        id
    }
}
