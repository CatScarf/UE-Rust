use crate::niagara_compute_execution_context::FNiagaraComputeExecutionContext;
use crate::niagara_data_interface_rw::INDEX_NONE_U32;

/// Render-thread GPU compute tick stage matching `ENiagaraGpuComputeTickStage`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraGpuComputeTickStage {
    #[default]
    PreInitViews,
    PostInitViews,
    PostOpaqueRender,
}

/// Feature requirement flags gathered from a `FNiagaraSystemInstance`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuProxyRequirements {
    pub requires_global_distance_field: bool,
    pub requires_depth_buffer: bool,
    pub requires_early_view_data: bool,
    pub requires_view_uniform_buffer: bool,
    pub requires_ray_tracing_scene: bool,
    pub requires_current_frame_ndc: bool,
}

/// Data interface per-instance byte payload slice routed to a DI proxy during `QueueTick`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraGpuTickDiEntry {
    pub proxy_id: u64,
    pub byte_offset: usize,
    pub byte_len: usize,
}

/// Queued GPU system tick packet matching `FNiagaraGPUSystemTick` consumed by the proxy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraQueuedGpuSystemTick {
    pub system_instance_id: u64,
    pub valid: bool,
    pub di_instance_blob: Vec<u8>,
    pub di_entries: Vec<FNiagaraGpuTickDiEntry>,
}

/// Render-thread data buffer slot per compute context (`DataBuffers_RT[2]`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuDataBufferSlot {
    pub allocated: bool,
    pub gpu_instance_count_offset: u32,
}

/// Per-emitter compute context runtime state tracked by `FNiagaraSystemGpuComputeProxy`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraProxyComputeContextState {
    pub context: FNiagaraComputeExecutionContext,
    pub has_ticked_this_frame_rt: bool,
    pub current_max_instances_rt: u32,
    pub cpu_readback_count: u32,
    pub data_buffers_rt: [FNiagaraGpuDataBufferSlot; 2],
}

/// Consumed DI payload record produced when `QueueTick` forwards per-instance data to proxies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FConsumedDiInstancePacket {
    pub proxy_id: u64,
    pub system_instance_id: u64,
    pub payload: Vec<u8>,
}

/// Render-thread proxy owning a Niagara system's GPU compute contexts and queued ticks.
#[derive(Clone, Debug)]
pub struct FNiagaraSystemGpuComputeProxy {
    pub system_instance_id: u64,
    pub system_lwc_tile: [f32; 3],
    pub requirements: FNiagaraGpuProxyRequirements,
    pub compute_tick_stage: ENiagaraGpuComputeTickStage,
    pub gpu_count_buffer_estimate: u32,
    pub compute_contexts: Vec<FNiagaraProxyComputeContextState>,
    pub pending_ticks: Vec<FNiagaraQueuedGpuSystemTick>,
    pub consumed_di_packets: Vec<FConsumedDiInstancePacket>,
    pub registered_with_dispatch: bool,
    pub uses_dummy_static_float_buffer: bool,
}

impl FNiagaraSystemGpuComputeProxy {
    /// Construct a GPU compute proxy and select its tick stage matching `FNiagaraSystemGpuComputeProxy`.
    pub fn new(
        system_instance_id: u64,
        system_lwc_tile: [f32; 3],
        requirements: FNiagaraGpuProxyRequirements,
        emitter_contexts: Vec<(FNiagaraComputeExecutionContext, u32)>,
        di_count_buffer_estimates: &[u32],
        has_valid_static_float_buffer: bool,
    ) -> Self {
        let mut gpu_count_buffer_estimate = 0u32;
        let mut compute_contexts = Vec::with_capacity(emitter_contexts.len());
        for (ctx, estimate) in emitter_contexts {
            gpu_count_buffer_estimate = gpu_count_buffer_estimate.saturating_add(estimate);
            compute_contexts.push(FNiagaraProxyComputeContextState {
                context: ctx,
                has_ticked_this_frame_rt: false,
                current_max_instances_rt: 0,
                cpu_readback_count: 0,
                data_buffers_rt: Default::default(),
            });
        }
        for &est in di_count_buffer_estimates {
            gpu_count_buffer_estimate = gpu_count_buffer_estimate.saturating_add(est);
        }

        let compute_tick_stage = select_compute_tick_stage(requirements);
        Self {
            system_instance_id,
            system_lwc_tile,
            requirements,
            compute_tick_stage,
            gpu_count_buffer_estimate,
            compute_contexts,
            pending_ticks: Vec::new(),
            consumed_di_packets: Vec::new(),
            registered_with_dispatch: false,
            uses_dummy_static_float_buffer: !has_valid_static_float_buffer,
        }
    }

    /// Register proxy on render thread and initialize context buffers (`AddToRenderThread`).
    pub fn add_to_render_thread(&mut self) {
        self.registered_with_dispatch = true;
        for entry in &mut self.compute_contexts {
            entry.has_ticked_this_frame_rt = false;
            entry.context.current_num_instances = 0;
            entry.current_max_instances_rt = 0;
            entry.cpu_readback_count = 0;
            entry.context.emitter_instance_readback.gpu_count_offset = INDEX_NONE_U32;
            for slot in &mut entry.data_buffers_rt {
                slot.allocated = true;
                slot.gpu_instance_count_offset = INDEX_NONE_U32;
            }
        }
    }

    /// Unregister proxy, release all ticks, and destroy context buffers (`RemoveFromRenderThread`).
    pub fn remove_from_render_thread(&mut self) {
        self.registered_with_dispatch = false;
        self.release_ticks(usize::MAX, true);
        for entry in &mut self.compute_contexts {
            entry.context.current_num_instances = 0;
            entry.context.count_offset_rt = INDEX_NONE_U32;
            entry.context.emitter_instance_readback.gpu_count_offset = INDEX_NONE_U32;
            for slot in &mut entry.data_buffers_rt {
                slot.allocated = false;
                slot.gpu_instance_count_offset = INDEX_NONE_U32;
            }
        }
    }

    /// Release all pending ticks on render thread (`ClearTicksFromRenderThread`).
    pub fn clear_ticks_from_render_thread(&mut self) {
        self.release_ticks(usize::MAX, true);
    }

    /// Queue a valid GPU system tick and forward DI per-instance data matching `QueueTick`.
    pub fn queue_tick(&mut self, tick: FNiagaraQueuedGpuSystemTick) -> bool {
        if !tick.valid {
            return false;
        }
        for entry in &tick.di_entries {
            let end = entry
                .byte_offset
                .saturating_add(entry.byte_len)
                .min(tick.di_instance_blob.len());
            if entry.byte_offset <= end {
                self.consumed_di_packets.push(FConsumedDiInstancePacket {
                    proxy_id: entry.proxy_id,
                    system_instance_id: tick.system_instance_id,
                    payload: tick.di_instance_blob[entry.byte_offset..end].to_vec(),
                });
            }
        }
        self.pending_ticks.push(tick);
        true
    }

    /// Release up to `num_ticks_to_release` ticks and reset per-frame RT state (`ReleaseTicks`).
    pub fn release_ticks(&mut self, num_ticks_to_release: usize, last_view_family: bool) -> usize {
        let count = num_ticks_to_release.min(self.pending_ticks.len());
        self.pending_ticks.drain(0..count);
        for entry in &mut self.compute_contexts {
            entry.has_ticked_this_frame_rt = false;
            entry.current_max_instances_rt = 0;
            if last_view_family {
                for slot in &mut entry.data_buffers_rt {
                    slot.gpu_instance_count_offset = INDEX_NONE_U32;
                }
            }
        }
        count
    }
}

/// Select the UE GPU compute tick stage from system feature requirements.
pub fn select_compute_tick_stage(req: FNiagaraGpuProxyRequirements) -> ENiagaraGpuComputeTickStage {
    if req.requires_global_distance_field
        || req.requires_depth_buffer
        || req.requires_ray_tracing_scene
        || req.requires_current_frame_ndc
    {
        ENiagaraGpuComputeTickStage::PostOpaqueRender
    } else if req.requires_early_view_data {
        ENiagaraGpuComputeTickStage::PostInitViews
    } else if req.requires_view_uniform_buffer {
        ENiagaraGpuComputeTickStage::PostOpaqueRender
    } else {
        ENiagaraGpuComputeTickStage::PreInitViews
    }
}
