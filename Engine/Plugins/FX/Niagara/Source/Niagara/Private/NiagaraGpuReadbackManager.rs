use std::collections::VecDeque;

/// GPU fence name matching `FNiagaraGpuReadbackManager::FenceName`.
pub const NIAGARA_GPU_READBACK_FENCE_NAME: &str = "NiagaraGpuReadback";

/// Byte slice readback request matching `FNiagaraGpuReadbackManager::FBufferRequest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraGpuBufferRequest {
    pub buffer_id: u64,
    pub offset: usize,
    pub size: usize,
}

/// Completed readback payload delivered to caller callbacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraReadbackDelivery {
    pub tag: u64,
    pub buffers: Vec<Vec<u8>>,
    pub wrote_fence_on_last_only: bool,
}

/// Pending asynchronous GPU readback entry matching `FNiagaraGpuReadbackManager::FPendingReadback`.
#[derive(Clone, Debug)]
pub struct FPendingGpuReadback {
    pub tag: u64,
    pub staging_buffers: Vec<Vec<u8>>,
    pub record_task_completed: bool,
    pub fence_signaled: bool,
    pub wrote_fence_on_last_only: bool,
}

/// Chronological FIFO GPU readback manager matching UE `FNiagaraGpuReadbackManager`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraGpuReadbackManager {
    pending_readbacks: VecDeque<FPendingGpuReadback>,
    deferred_after_execute: Vec<FPendingGpuReadback>,
    pub completed_deliveries: Vec<FNiagaraReadbackDelivery>,
}

impl FNiagaraGpuReadbackManager {
    /// Construct an empty GPU readback manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the number of pending readbacks awaiting fence completion.
    pub fn pending_count(&self) -> usize {
        self.pending_readbacks.len()
    }

    /// Return the number of RDG readbacks awaiting `on_graph_post_execute`.
    pub fn deferred_count(&self) -> usize {
        self.deferred_after_execute.len()
    }

    /// Enqueue a single-buffer readback immediately matching `EnqueueReadback(RHICmdList, ...)`.
    pub fn enqueue_readback(&mut self, tag: u64, source: &[u8], offset: usize, num_bytes: usize) {
        let slice = slice_padded(source, offset, num_bytes);
        self.pending_readbacks.push_back(FPendingGpuReadback {
            tag,
            staging_buffers: vec![slice],
            record_task_completed: true,
            fence_signaled: false,
            wrote_fence_on_last_only: true,
        });
    }

    /// Enqueue a multi-buffer readback batch writing one fence on the final buffer (`EnqueueReadbacks`).
    pub fn enqueue_readbacks(&mut self, tag: u64, sources: &[(&[u8], usize, usize)]) {
        if sources.is_empty() {
            return;
        }
        let staging_buffers = sources
            .iter()
            .map(|(src, off, sz)| slice_padded(src, *off, *sz))
            .collect();
        self.pending_readbacks.push_back(FPendingGpuReadback {
            tag,
            staging_buffers,
            record_task_completed: true,
            fence_signaled: false,
            wrote_fence_on_last_only: true,
        });
    }

    /// Stage an RDG readback moved into the pending queue upon graph execution (`EnqueueAfterExecute`).
    pub fn enqueue_rdg_readback(&mut self, tag: u64, sources: &[(&[u8], usize, usize)]) {
        if sources.is_empty() {
            return;
        }
        let staging_buffers = sources
            .iter()
            .map(|(src, off, sz)| slice_padded(src, *off, *sz))
            .collect();
        self.deferred_after_execute.push(FPendingGpuReadback {
            tag,
            staging_buffers,
            record_task_completed: false,
            fence_signaled: false,
            wrote_fence_on_last_only: true,
        });
    }

    /// Move staged RDG readbacks into `pending_readbacks` matching `AddPostExecuteCallback`.
    pub fn on_graph_post_execute(&mut self) {
        for rb in self.deferred_after_execute.drain(..) {
            self.pending_readbacks.push_back(rb);
        }
    }

    /// Mark a pending readback's record task and/or GPU fence complete for deterministic testing.
    pub fn set_readback_status(
        &mut self,
        index: usize,
        record_completed: bool,
        fence_signaled: bool,
    ) {
        if let Some(rb) = self.pending_readbacks.get_mut(index) {
            rb.record_task_completed = record_completed;
            rb.fence_signaled = fence_signaled;
        }
    }

    /// Poll completed readbacks in strict FIFO insertion order matching `Tick`.
    pub fn tick(&mut self) -> usize {
        self.tick_internal(false)
    }

    /// Flush all pending readbacks ignoring fences matching `WaitCompletion`.
    pub fn wait_completion(&mut self) -> usize {
        self.on_graph_post_execute();
        self.tick_internal(true)
    }

    /// Drain ready readbacks from the head of the queue matching `TickInternal`.
    fn tick_internal(&mut self, assume_gpu_idle: bool) -> usize {
        let mut drained = 0usize;
        while let Some(front) = self.pending_readbacks.front() {
            if !assume_gpu_idle && (!front.record_task_completed || !front.fence_signaled) {
                break;
            }
            if let Some(rb) = self.pending_readbacks.pop_front() {
                self.completed_deliveries.push(FNiagaraReadbackDelivery {
                    tag: rb.tag,
                    buffers: rb.staging_buffers,
                    wrote_fence_on_last_only: rb.wrote_fence_on_last_only,
                });
                drained += 1;
            }
        }
        drained
    }
}

/// Copy `[offset..offset+num_bytes]` from `source`, zero-padding any bytes past the end.
fn slice_padded(source: &[u8], offset: usize, num_bytes: usize) -> Vec<u8> {
    let mut out = vec![0u8; num_bytes];
    if offset < source.len() {
        let avail = (source.len() - offset).min(num_bytes);
        out[..avail].copy_from_slice(&source[offset..offset + avail]);
    }
    out
}
