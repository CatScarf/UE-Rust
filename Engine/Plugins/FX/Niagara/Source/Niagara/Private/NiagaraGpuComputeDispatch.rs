use parking_lot::Mutex;

use crate::niagara_data_channel_data::FNiagaraDataChannelDataProxy;
use crate::niagara_data_interface_rw::{FNiagaraSimStageDispatchArgs, INDEX_NONE_U32};
use crate::niagara_gpu_instance_count_manager::{
    ENiagaraGPUCountUpdatePhase, ENiagaraGpuComputeTickStage, FNiagaraGPUInstanceCountManager,
};

/// Canonical FX system interface identifier matching `FNiagaraGpuComputeDispatch::Name`.
pub const NIAGARA_GPU_COMPUTE_DISPATCH_NAME: &str = "FNiagaraGpuComputeDispatch";

/// Number of GPU compute tick stages (`PreInitViews`, `PostInitViews`, `PostOpaqueRender`).
pub const NUM_GPU_COMPUTE_TICK_STAGES: usize = 3;

/// Simulation stage work item inside a GPU dispatch group (`FNiagaraGpuDispatchInstance`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraGpuDispatchInstance {
    pub proxy_id: u64,
    pub simulation_stage_index: u32,
    pub iteration_index: u32,
    pub dispatch_args: FNiagaraSimStageDispatchArgs,
}

/// Synchronized batch of GPU dispatches sharing one barrier (`FNiagaraGpuDispatchGroup`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuDispatchGroup {
    pub ticks_with_per_instance_data: Vec<u64>,
    pub dispatch_instances: Vec<FNiagaraGpuDispatchInstance>,
    pub free_id_updates: Vec<u64>,
}

/// Ordered sequence of dispatch groups for a single tick stage (`FNiagaraGpuDispatchList`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraGpuDispatchList {
    pub counts_to_release: Vec<u32>,
    pub dispatch_groups: Vec<FNiagaraGpuDispatchGroup>,
}

impl FNiagaraGpuDispatchList {
    /// Ensure at least `last_group` dispatch groups are pre-allocated.
    pub fn pre_allocate_groups(&mut self, last_group: usize) {
        if last_group > self.dispatch_groups.len() {
            self.dispatch_groups
                .resize_with(last_group, FNiagaraGpuDispatchGroup::default);
        }
    }

    /// Return true when at least one dispatch group is queued.
    pub fn has_work(&self) -> bool {
        !self.dispatch_groups.is_empty()
    }

    /// Clear queued dispatch groups and deferred release counters.
    pub fn clear(&mut self) {
        self.counts_to_release.clear();
        self.dispatch_groups.clear();
    }
}

/// Pending GPU system tick submitted by a compute proxy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraQueuedGpuTick {
    pub proxy_id: u64,
    pub b_reset: bool,
    pub count_buffer_offset: u32,
    pub stages: Vec<FNiagaraSimStageDispatchArgs>,
}

/// Proxy metadata registered with `FNiagaraGpuComputeDispatch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraGpuComputeProxyEntry {
    pub proxy_id: u64,
    pub tick_stage: ENiagaraGpuComputeTickStage,
    pub b_requires_global_distance_field: bool,
    pub b_requires_depth_buffer: bool,
    pub b_requires_early_view_data: bool,
    pub b_requires_ray_tracing_scene: bool,
    pub b_requires_current_frame_ndc: bool,
    pub count_buffer_estimate: u32,
    pub pending_ticks: Vec<FNiagaraQueuedGpuTick>,
    pub last_readback_count: u32,
}

impl Default for FNiagaraGpuComputeProxyEntry {
    /// Construct a default GPU compute proxy targeting `PreInitViews`.
    fn default() -> Self {
        Self {
            proxy_id: 0,
            tick_stage: ENiagaraGpuComputeTickStage::PreInitViews,
            b_requires_global_distance_field: false,
            b_requires_depth_buffer: false,
            b_requires_early_view_data: false,
            b_requires_ray_tracing_scene: false,
            b_requires_current_frame_ndc: false,
            count_buffer_estimate: 1,
            pending_ticks: Vec::new(),
            last_readback_count: 0,
        }
    }
}

/// GPU sort registration entry tracked by `FNiagaraGpuComputeDispatch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraQueuedGpuSortTask {
    pub proxy_id: u64,
    pub particle_count: u32,
    pub count_buffer_offset: u32,
}

/// Render-thread GPU simulation batcher matching UE `FNiagaraGpuComputeDispatch`.
pub struct FNiagaraGpuComputeDispatch {
    pub count_manager: FNiagaraGPUInstanceCountManager,
    proxies_per_stage: [Vec<FNiagaraGpuComputeProxyEntry>; NUM_GPU_COMPUTE_TICK_STAGES],
    dispatch_list_per_stage: [FNiagaraGpuDispatchList; NUM_GPU_COMPUTE_TICK_STAGES],
    ndc_data_proxies: Vec<FNiagaraDataChannelDataProxy>,
    simulations_to_sort: Mutex<Vec<FNiagaraQueuedGpuSortTask>>,
    num_proxies_global_distance_field: u32,
    num_proxies_depth_buffer: u32,
    num_proxies_early_view_data: u32,
    num_proxies_ray_tracing_scene: u32,
    num_proxies_current_frame_ndc: u32,
    proxy_gpu_count_buffer_estimate: u32,
    pub frames_before_tick_flush: u32,
    pub max_ticks_to_flush: usize,
    pub total_dispatches_this_frame: u32,
    pub b_is_executing_first_dispatch_group: bool,
    pub b_is_executing_last_dispatch_group: bool,
}

impl Default for FNiagaraGpuComputeDispatch {
    /// Construct an empty GPU compute dispatcher with default flush threshold.
    fn default() -> Self {
        Self {
            count_manager: FNiagaraGPUInstanceCountManager::new(),
            proxies_per_stage: std::array::from_fn(|_| Vec::new()),
            dispatch_list_per_stage: std::array::from_fn(|_| FNiagaraGpuDispatchList::default()),
            ndc_data_proxies: Vec::new(),
            simulations_to_sort: Mutex::new(Vec::new()),
            num_proxies_global_distance_field: 0,
            num_proxies_depth_buffer: 0,
            num_proxies_early_view_data: 0,
            num_proxies_ray_tracing_scene: 0,
            num_proxies_current_frame_ndc: 0,
            proxy_gpu_count_buffer_estimate: 0,
            frames_before_tick_flush: 0,
            max_ticks_to_flush: usize::MAX,
            total_dispatches_this_frame: 0,
            b_is_executing_first_dispatch_group: false,
            b_is_executing_last_dispatch_group: false,
        }
    }
}

impl FNiagaraGpuComputeDispatch {
    /// Map a tick stage enum to its `[0..3)` array slot.
    fn stage_index(stage: ENiagaraGpuComputeTickStage) -> usize {
        match stage {
            ENiagaraGpuComputeTickStage::PreInitViews => 0,
            ENiagaraGpuComputeTickStage::PostInitViews => 1,
            ENiagaraGpuComputeTickStage::PostOpaqueRender => 2,
        }
    }

    /// Register a GPU compute proxy and update aggregate scene-feature requirement counts.
    pub fn add_gpu_compute_proxy(&mut self, proxy: FNiagaraGpuComputeProxyEntry) {
        if proxy.b_requires_global_distance_field {
            self.num_proxies_global_distance_field += 1;
        }
        if proxy.b_requires_depth_buffer {
            self.num_proxies_depth_buffer += 1;
        }
        if proxy.b_requires_early_view_data {
            self.num_proxies_early_view_data += 1;
        }
        if proxy.b_requires_ray_tracing_scene {
            self.num_proxies_ray_tracing_scene += 1;
        }
        if proxy.b_requires_current_frame_ndc {
            self.num_proxies_current_frame_ndc += 1;
        }
        self.proxy_gpu_count_buffer_estimate = self
            .proxy_gpu_count_buffer_estimate
            .saturating_add(proxy.count_buffer_estimate);
        self.proxies_per_stage[Self::stage_index(proxy.tick_stage)].push(proxy);
    }

    /// Unregister a GPU compute proxy by ID and decrement aggregate requirement counts.
    pub fn remove_gpu_compute_proxy(&mut self, proxy_id: u64) -> bool {
        for stage_proxies in &mut self.proxies_per_stage {
            if let Some(pos) = stage_proxies.iter().position(|p| p.proxy_id == proxy_id) {
                let removed = stage_proxies.swap_remove(pos);
                if removed.b_requires_global_distance_field {
                    self.num_proxies_global_distance_field =
                        self.num_proxies_global_distance_field.saturating_sub(1);
                }
                if removed.b_requires_depth_buffer {
                    self.num_proxies_depth_buffer = self.num_proxies_depth_buffer.saturating_sub(1);
                }
                if removed.b_requires_early_view_data {
                    self.num_proxies_early_view_data =
                        self.num_proxies_early_view_data.saturating_sub(1);
                }
                if removed.b_requires_ray_tracing_scene {
                    self.num_proxies_ray_tracing_scene =
                        self.num_proxies_ray_tracing_scene.saturating_sub(1);
                }
                if removed.b_requires_current_frame_ndc {
                    self.num_proxies_current_frame_ndc =
                        self.num_proxies_current_frame_ndc.saturating_sub(1);
                }
                self.proxy_gpu_count_buffer_estimate = self
                    .proxy_gpu_count_buffer_estimate
                    .saturating_sub(removed.count_buffer_estimate);
                return true;
            }
        }
        false
    }

    /// Enqueue a pending tick onto a registered proxy.
    pub fn queue_proxy_tick(&mut self, tick: FNiagaraQueuedGpuTick) -> bool {
        for stage_proxies in &mut self.proxies_per_stage {
            if let Some(proxy) = stage_proxies
                .iter_mut()
                .find(|p| p.proxy_id == tick.proxy_id)
            {
                proxy.pending_ticks.push(tick);
                return true;
            }
        }
        false
    }

    /// Register a Niagara data-channel render proxy with the dispatcher.
    pub fn add_ndc_data_proxy(&mut self, proxy: FNiagaraDataChannelDataProxy) {
        self.ndc_data_proxies.push(proxy);
    }

    /// Remove and clean up all NDC render proxies matching `debug_name`.
    pub fn remove_ndc_data_proxy(&mut self, debug_name: &str) -> bool {
        if let Some(pos) = self
            .ndc_data_proxies
            .iter()
            .position(|p| p.debug_name == debug_name)
        {
            let mut removed = self.ndc_data_proxies.swap_remove(pos);
            removed.on_removed_from_dispatcher(&mut self.count_manager);
            return true;
        }
        false
    }

    /// Return true when any registered GPU proxy samples the Global Distance Field.
    pub fn uses_global_distance_field(&self) -> bool {
        self.num_proxies_global_distance_field > 0
    }

    /// Return true when any registered GPU proxy reads the scene depth buffer.
    pub fn uses_depth_buffer(&self) -> bool {
        self.num_proxies_depth_buffer > 0
    }

    /// Return true when any registered GPU proxy needs early view uniform data.
    pub fn requires_early_view_uniform_buffer(&self) -> bool {
        self.num_proxies_early_view_data > 0
    }

    /// Return true when any registered GPU proxy queries the ray-tracing scene.
    pub fn requires_ray_tracing_scene(&self) -> bool {
        self.num_proxies_ray_tracing_scene > 0
    }

    /// Queue a GPU particle sorting task for the next `PostRenderOpaque` pass.
    pub fn add_sorted_gpu_simulation(&self, task: FNiagaraQueuedGpuSortTask) -> bool {
        if task.particle_count == 0 {
            return false;
        }
        self.simulations_to_sort.lock().push(task);
        true
    }

    /// Build per-stage dispatch groups from all proxies' pending ticks and begin NDC frames.
    pub fn prepare_all_ticks(&mut self) {
        self.count_manager
            .resize_buffers(self.proxy_gpu_count_buffer_estimate as usize);
        for ndc in &mut self.ndc_data_proxies {
            ndc.begin_frame(&mut self.count_manager);
        }
        self.count_manager.process_init_instance_count_tasks();

        for stage_idx in 0..NUM_GPU_COMPUTE_TICK_STAGES {
            let list = &mut self.dispatch_list_per_stage[stage_idx];
            list.clear();
            for proxy in &mut self.proxies_per_stage[stage_idx] {
                let take_count = proxy.pending_ticks.len().min(self.max_ticks_to_flush);
                let ticks: Vec<FNiagaraQueuedGpuTick> =
                    proxy.pending_ticks.drain(..take_count).collect();
                let mut group_cursor = 0usize;
                for tick in ticks {
                    if tick.b_reset && tick.count_buffer_offset != INDEX_NONE_U32 {
                        list.counts_to_release.push(tick.count_buffer_offset);
                    }
                    let num_stages = tick.stages.len().max(1);
                    list.pre_allocate_groups(group_cursor + num_stages);
                    list.dispatch_groups[group_cursor]
                        .ticks_with_per_instance_data
                        .push(tick.proxy_id);
                    for (sim_stage_idx, args) in tick.stages.into_iter().enumerate() {
                        list.dispatch_groups[group_cursor + sim_stage_idx]
                            .dispatch_instances
                            .push(FNiagaraGpuDispatchInstance {
                                proxy_id: tick.proxy_id,
                                simulation_stage_index: sim_stage_idx as u32,
                                iteration_index: 0,
                                dispatch_args: args,
                            });
                    }
                    group_cursor += num_stages;
                }
            }
        }
    }

    /// Execute all prepared dispatch groups for `stage` and return the dispatch count.
    pub fn execute_ticks(&mut self, stage: ENiagaraGpuComputeTickStage) -> u32 {
        let stage_idx = Self::stage_index(stage);
        let group_count = self.dispatch_list_per_stage[stage_idx]
            .dispatch_groups
            .len();
        let mut dispatched = 0u32;

        for g in 0..group_count {
            self.b_is_executing_first_dispatch_group = g == 0;
            self.b_is_executing_last_dispatch_group = g + 1 == group_count;
            let count = self.dispatch_list_per_stage[stage_idx].dispatch_groups[g]
                .dispatch_instances
                .len() as u32;
            dispatched += count;
        }

        self.b_is_executing_first_dispatch_group = false;
        self.b_is_executing_last_dispatch_group = false;
        self.total_dispatches_this_frame += dispatched;

        let release_list =
            std::mem::take(&mut self.dispatch_list_per_stage[stage_idx].counts_to_release);
        self.count_manager.free_entry_array(&release_list);
        self.dispatch_list_per_stage[stage_idx].clear();

        let update_phase = match stage {
            ENiagaraGpuComputeTickStage::PostOpaqueRender => {
                ENiagaraGPUCountUpdatePhase::PostOpaque
            }
            _ => ENiagaraGPUCountUpdatePhase::PreOpaque,
        };
        self.count_manager
            .update_draw_indirect_buffers(update_phase);
        dispatched
    }

    /// Apply GPU instance-count readback values back to waiting proxy entries.
    pub fn apply_count_readback(&mut self, counts: &[u32]) {
        for stage_proxies in &mut self.proxies_per_stage {
            for proxy in stage_proxies {
                if let Some(last_tick) = proxy.pending_ticks.last() {
                    let off = last_tick.count_buffer_offset as usize;
                    if let Some(&val) = counts.get(off) {
                        proxy.last_readback_count = val;
                    }
                }
            }
        }
    }

    /// Flush queued ticks when unfocused frames build up beyond threshold or forced.
    pub fn process_pending_ticks_flush(
        &mut self,
        b_force_flush: bool,
        max_queued_frames: u32,
    ) -> u32 {
        self.frames_before_tick_flush = self.frames_before_tick_flush.saturating_add(1);
        if !b_force_flush && self.frames_before_tick_flush < max_queued_frames {
            return 0;
        }
        self.frames_before_tick_flush = 0;
        self.prepare_all_ticks();
        let d0 = self.execute_ticks(ENiagaraGpuComputeTickStage::PreInitViews);
        let d1 = self.execute_ticks(ENiagaraGpuComputeTickStage::PostInitViews);
        let d2 = self.execute_ticks(ENiagaraGpuComputeTickStage::PostOpaqueRender);
        self.finish_dispatches();
        d0 + d1 + d2
    }

    /// End the render frame, draining NDC readbacks and resetting per-frame counters.
    pub fn finish_dispatches(&mut self) {
        for ndc in &mut self.ndc_data_proxies {
            let _ = ndc.end_frame(&mut self.count_manager);
        }
        self.simulations_to_sort.lock().clear();
        self.total_dispatches_this_frame = 0;
    }

    /// Return the count of queued GPU sort tasks waiting for the current frame.
    pub fn pending_sort_task_count(&self) -> usize {
        self.simulations_to_sort.lock().len()
    }
}
