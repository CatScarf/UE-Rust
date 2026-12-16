use crate::niagara_data_interface_async_gpu_trace::{
    ENDICollisionQueryAsyncGpuTraceProvider, FNiagaraAsyncGpuTraceProviderCapabilities,
    FNiagaraAsyncGpuTraceRequest, FNiagaraAsyncGpuTraceResult,
};
use hashbrown::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};

static ASYNC_TRACE_SCRATCH_BUCKET_SIZE: AtomicI32 = AtomicI32::new(1024);
static ASYNC_TRACE_COUNTS_SCRATCH_BUCKET_SIZE: AtomicI32 = AtomicI32::new(3 * 256);

/// Scratch pad sub-allocation slice inside the shared async GPU trace buffers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FAsyncGpuTraceAllocation {
    pub offset: u32,
    pub count: u32,
    pub valid: bool,
}

/// Per-DI-proxy trace dispatch record matching UE `FNiagaraAsyncGpuTraceDispatchInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraAsyncGpuTraceHelperDispatch {
    pub trace_requests: FAsyncGpuTraceAllocation,
    pub trace_results: FAsyncGpuTraceAllocation,
    pub last_frame_trace_results: FAsyncGpuTraceAllocation,
    pub trace_counts: FAsyncGpuTraceAllocation,
    pub max_traces: u32,
    pub max_retraces: u32,
    pub provider_type: ENDICollisionQueryAsyncGpuTraceProvider,
}

impl FNiagaraAsyncGpuTraceHelperDispatch {
    /// Return true when `max_traces > 0` matching `IsValid`.
    pub fn is_valid(&self) -> bool {
        self.max_traces > 0
    }

    /// Reset transient dispatch allocations while preserving defaults matching `Reset`.
    pub fn reset(&mut self) {
        self.trace_requests = FAsyncGpuTraceAllocation::default();
        self.trace_results = FAsyncGpuTraceAllocation::default();
        self.trace_counts = FAsyncGpuTraceAllocation::default();
        self.max_traces = 0;
        self.max_retraces = 0;
        self.provider_type = ENDICollisionQueryAsyncGpuTraceProvider::Default;
    }
}

/// Per-frame GPU async ray trace scratch manager and collision-group registry matching `FNiagaraAsyncGpuTraceHelper`.
#[derive(Clone, Debug)]
pub struct FNiagaraAsyncGpuTraceHelper {
    pub capabilities: FNiagaraAsyncGpuTraceProviderCapabilities,
    pub trace_requests_buffer: Vec<FNiagaraAsyncGpuTraceRequest>,
    pub trace_results_buffer: Vec<FNiagaraAsyncGpuTraceResult>,
    pub prev_results_buffer: Vec<FNiagaraAsyncGpuTraceResult>,
    pub trace_counts_buffer: Vec<u32>,
    pub dispatches: HashMap<u64, FNiagaraAsyncGpuTraceHelperDispatch>,
    pub previous_frame_dispatches: HashMap<u64, FNiagaraAsyncGpuTraceHelperDispatch>,
    pub dummy_dispatch: FNiagaraAsyncGpuTraceHelperDispatch,
    pub collision_group_map: HashMap<u64, u32>,
    pub free_gpu_ray_traced_collision_groups: Vec<i32>,
    pub num_gpu_ray_traced_collision_groups: i32,
    pub b_collision_group_map_dirty: bool,
    pub collision_group_rebuild_count: u32,
}

impl Default for FNiagaraAsyncGpuTraceHelper {
    /// Construct a trace helper with default HWRT/GSDF capabilities.
    fn default() -> Self {
        Self {
            capabilities: FNiagaraAsyncGpuTraceProviderCapabilities::default(),
            trace_requests_buffer: Vec::new(),
            trace_results_buffer: Vec::new(),
            prev_results_buffer: Vec::new(),
            trace_counts_buffer: Vec::new(),
            dispatches: HashMap::new(),
            previous_frame_dispatches: HashMap::new(),
            dummy_dispatch: FNiagaraAsyncGpuTraceHelperDispatch::default(),
            collision_group_map: HashMap::new(),
            free_gpu_ray_traced_collision_groups: Vec::new(),
            num_gpu_ray_traced_collision_groups: 0,
            b_collision_group_map_dirty: true,
            collision_group_rebuild_count: 0,
        }
    }
}

impl FNiagaraAsyncGpuTraceHelper {
    /// Return configured scratch pad bucket sizes matching CVars.
    pub fn scratch_bucket_sizes() -> (i32, i32) {
        (
            ASYNC_TRACE_SCRATCH_BUCKET_SIZE.load(Ordering::Acquire),
            ASYNC_TRACE_COUNTS_SCRATCH_BUCKET_SIZE.load(Ordering::Acquire),
        )
    }

    /// Promote current dispatches and results to previous-frame slots and reset scratch allocations matching `BeginFrame`.
    pub fn begin_frame(&mut self) {
        self.previous_frame_dispatches = std::mem::take(&mut self.dispatches);
        self.prev_results_buffer = std::mem::take(&mut self.trace_results_buffer);
        self.trace_requests_buffer.clear();
        self.trace_counts_buffer.clear();
        self.dummy_dispatch.reset();
    }

    /// Rebuild dirty collision group hash map after opaque rendering matching `PostRenderOpaque`.
    pub fn post_render_opaque(&mut self) {
        if self.b_collision_group_map_dirty {
            self.collision_group_rebuild_count =
                self.collision_group_rebuild_count.saturating_add(1);
            self.b_collision_group_map_dirty = false;
        }
    }

    /// Accumulate ray count for `dispatch_key` matching `AddToDispatch`.
    pub fn add_to_dispatch(
        &mut self,
        dispatch_key: u64,
        max_rays: u32,
        max_retraces: u32,
        provider_type: ENDICollisionQueryAsyncGpuTraceProvider,
    ) {
        let entry = self.dispatches.entry(dispatch_key).or_default();
        entry.max_traces = entry.max_traces.saturating_add(max_rays);
        entry.max_retraces = max_retraces;
        entry.provider_type = provider_type;
    }

    /// Allocate scratch slices for `dispatch_key` and link previous frame results matching `BuildDispatch`.
    pub fn build_dispatch(&mut self, dispatch_key: u64) -> bool {
        let Some(dispatch) = self.dispatches.get_mut(&dispatch_key) else {
            return false;
        };
        if !dispatch.trace_requests.valid {
            let count = dispatch.max_traces;
            let req_offset = self.trace_requests_buffer.len() as u32;
            self.trace_requests_buffer.resize(
                self.trace_requests_buffer.len() + count as usize,
                FNiagaraAsyncGpuTraceRequest::default(),
            );
            dispatch.trace_requests = FAsyncGpuTraceAllocation {
                offset: req_offset,
                count,
                valid: true,
            };

            let res_offset = self.trace_results_buffer.len() as u32;
            self.trace_results_buffer.resize(
                self.trace_results_buffer.len() + count as usize,
                FNiagaraAsyncGpuTraceResult::default(),
            );
            dispatch.trace_results = FAsyncGpuTraceAllocation {
                offset: res_offset,
                count,
                valid: true,
            };

            let cnt_offset = self.trace_counts_buffer.len() as u32;
            self.trace_counts_buffer
                .resize(self.trace_counts_buffer.len() + 3, 0);
            dispatch.trace_counts = FAsyncGpuTraceAllocation {
                offset: cnt_offset,
                count: 3,
                valid: true,
            };

            if let Some(prev) = self.previous_frame_dispatches.get(&dispatch_key)
                && prev.trace_results.valid
            {
                dispatch.last_frame_trace_results = prev.trace_results;
            } else {
                dispatch.last_frame_trace_results = dispatch.trace_results;
            }
        }
        true
    }

    /// Allocate a 1-element dummy dispatch matching `BuildDummyDispatch`.
    pub fn build_dummy_dispatch(&mut self) {
        if !self.dummy_dispatch.trace_requests.valid {
            let req_offset = self.trace_requests_buffer.len() as u32;
            self.trace_requests_buffer
                .push(FNiagaraAsyncGpuTraceRequest::default());
            let res_offset = self.trace_results_buffer.len() as u32;
            self.trace_results_buffer
                .push(FNiagaraAsyncGpuTraceResult::default());
            let cnt_offset = self.trace_counts_buffer.len() as u32;
            self.trace_counts_buffer.extend_from_slice(&[0, 0, 0]);

            self.dummy_dispatch = FNiagaraAsyncGpuTraceHelperDispatch {
                trace_requests: FAsyncGpuTraceAllocation {
                    offset: req_offset,
                    count: 1,
                    valid: true,
                },
                trace_results: FAsyncGpuTraceAllocation {
                    offset: res_offset,
                    count: 1,
                    valid: true,
                },
                last_frame_trace_results: FAsyncGpuTraceAllocation {
                    offset: res_offset,
                    count: 1,
                    valid: true,
                },
                trace_counts: FAsyncGpuTraceAllocation {
                    offset: cnt_offset,
                    count: 3,
                    valid: true,
                },
                max_traces: 0,
                max_retraces: 0,
                provider_type: ENDICollisionQueryAsyncGpuTraceProvider::None,
            };
        }
    }

    /// Look up a built dispatch by key matching `GetDispatch`.
    pub fn get_dispatch(&self, dispatch_key: u64) -> Option<&FNiagaraAsyncGpuTraceHelperDispatch> {
        self.dispatches
            .get(&dispatch_key)
            .filter(|d| d.trace_requests.valid)
    }

    /// Return the dummy dispatch matching `GetDummyDispatch`.
    pub fn get_dummy_dispatch(&self) -> Option<&FNiagaraAsyncGpuTraceHelperDispatch> {
        self.dummy_dispatch
            .trace_requests
            .valid
            .then_some(&self.dummy_dispatch)
    }

    /// Resolve default provider considering whether the frame built a ray tracing TLAS matching `EndFrame`.
    pub fn resolve_end_frame_default_provider(
        &self,
        has_ray_tracing_tlas: bool,
    ) -> ENDICollisionQueryAsyncGpuTraceProvider {
        for &candidate in &self.capabilities.provider_priority {
            if candidate == ENDICollisionQueryAsyncGpuTraceProvider::HWRT && !has_ray_tracing_tlas {
                continue;
            }
            let resolved = self.capabilities.resolve_supported_type(candidate);
            if resolved != ENDICollisionQueryAsyncGpuTraceProvider::None {
                return resolved;
            }
        }
        ENDICollisionQueryAsyncGpuTraceProvider::None
    }

    /// Issue traces for all active dispatches at end of frame matching `EndFrame`.
    pub fn end_frame<F>(&mut self, has_ray_tracing_tlas: bool, mut trace_fn: F) -> u32
    where
        F: FnMut(
            ENDICollisionQueryAsyncGpuTraceProvider,
            FNiagaraAsyncGpuTraceRequest,
        ) -> Option<FNiagaraAsyncGpuTraceResult>,
    {
        if self.dispatches.is_empty() {
            return 0;
        }
        let default_provider = self.resolve_end_frame_default_provider(has_ray_tracing_tlas);
        let mut issued_dispatches = 0u32;
        for dispatch in self.dispatches.values() {
            if dispatch.max_traces == 0 || !dispatch.trace_requests.valid {
                continue;
            }
            let effective_provider = match dispatch.provider_type {
                ENDICollisionQueryAsyncGpuTraceProvider::Default => default_provider,
                ENDICollisionQueryAsyncGpuTraceProvider::HWRT if !has_ray_tracing_tlas => {
                    ENDICollisionQueryAsyncGpuTraceProvider::None
                }
                other => self.capabilities.resolve_supported_type(other),
            };
            let req_start = dispatch.trace_requests.offset as usize;
            let res_start = dispatch.trace_results.offset as usize;
            let count = dispatch.max_traces as usize;
            if effective_provider == ENDICollisionQueryAsyncGpuTraceProvider::None {
                for i in 0..count {
                    if let Some(dst) = self.trace_results_buffer.get_mut(res_start + i) {
                        *dst = FNiagaraAsyncGpuTraceResult::default();
                    }
                }
            } else {
                issued_dispatches += 1;
                for i in 0..count {
                    if let Some(&req) = self.trace_requests_buffer.get(req_start + i)
                        && let Some(dst) = self.trace_results_buffer.get_mut(res_start + i)
                    {
                        *dst = trace_fn(effective_provider, req).unwrap_or_default();
                    }
                }
            }
        }
        issued_dispatches
    }

    /// Assign a primitive to a ray-traced collision group matching `SetPrimitiveCollisionGroup`.
    pub fn set_primitive_collision_group(&mut self, primitive_id: u64, collision_group: u32) {
        self.collision_group_map
            .insert(primitive_id, collision_group);
        self.b_collision_group_map_dirty = true;
    }

    /// Acquire a collision group ID from the free pool or bump allocator matching `AcquireGPURayTracedCollisionGroup_GT`.
    pub fn acquire_gpu_ray_traced_collision_group(&mut self) -> i32 {
        if let Some(recycled) = self.free_gpu_ray_traced_collision_groups.pop() {
            return recycled;
        }
        let id = self.num_gpu_ray_traced_collision_groups;
        self.num_gpu_ray_traced_collision_groups += 1;
        id
    }

    /// Return a collision group ID to the free pool matching `ReleaseGPURayTracedCollisionGroup_GT`.
    pub fn release_gpu_ray_traced_collision_group(&mut self, collision_group: i32) {
        self.free_gpu_ray_traced_collision_groups
            .push(collision_group);
    }

    /// Mark the collision group hash map dirty when GPU scene instances change matching `OnPrimitiveGPUSceneInstancesDirtied`.
    pub fn on_primitive_gpu_scene_instances_dirtied(&mut self) {
        self.b_collision_group_map_dirty = true;
    }
}
