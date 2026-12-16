use std::sync::Arc;

use parking_lot::Mutex;

use crate::compiled_data::{ENiagaraSimTarget, FNiagaraDataSetCompiledData};
use crate::dataset::{FNiagaraDataBuffer, FNiagaraDataSet};
use crate::niagara_data_channel::{
    ETickingGroup, FNiagaraDataChannelGameData, FNiagaraDataChannelLayoutInfo, UNiagaraDataChannel,
};
use crate::niagara_data_interface_rw::INDEX_NONE_U32;
use crate::niagara_gpu_instance_count_manager::FNiagaraGPUInstanceCountManager;

/// Minimum instance capacity allocated when batching accumulated game-thread writes.
const ACCUMULATED_WRITE_MIN_CAPACITY: i32 = 128;

/// GPU-to-CPU readback metadata matching UE `FNDCGpuReadbackInfo`.
pub struct FNDCGpuReadbackInfo {
    pub buffer: FNiagaraDataBuffer,
    pub gpu_instance_count_offset: u32,
    pub b_publish_to_cpu: bool,
    pub b_publish_to_game: bool,
    pub lwc_tile: [f32; 3],
}

/// Typed publish payload consumed by `FNiagaraDataChannelData`.
pub struct FNiagaraDataChannelDataPublishRequest {
    pub data: Option<FNiagaraDataBuffer>,
    pub game_data: Option<FNiagaraDataChannelGameData>,
    pub b_visible_to_game: bool,
    pub b_visible_to_cpu_sims: bool,
    pub b_visible_to_gpu_sims: bool,
    pub lwc_tile: [f32; 3],
    pub debug_source: String,
}

impl Default for FNiagaraDataChannelDataPublishRequest {
    /// Construct an empty, non-visible data-channel publish request.
    fn default() -> Self {
        Self {
            data: None,
            game_data: None,
            b_visible_to_game: false,
            b_visible_to_cpu_sims: false,
            b_visible_to_gpu_sims: false,
            lwc_tile: [0.0; 3],
            debug_source: String::new(),
        }
    }
}

/// Render-thread proxy mirroring UE `FNiagaraDataChannelDataProxy`.
pub struct FNiagaraDataChannelDataProxy {
    pub gpu_data_set: FNiagaraDataSet,
    pub curr_frame_data: Option<FNiagaraDataBuffer>,
    pub curr_frame_count_offset: u32,
    pub prev_frame_data: Option<FNiagaraDataBuffer>,
    pub prev_frame_count_offset: u32,
    pub b_needs_prev_frame_data: bool,
    pub b_has_pending_cpu_update: bool,
    pub b_retain_gpu_data_if_pending_cpu_update: bool,
    pub layout_info: Arc<FNiagaraDataChannelLayoutInfo>,
    pub pending_cpu_buffers: Vec<FNiagaraDataBuffer>,
    pub current_cpu_buffers: Vec<FNiagaraDataBuffer>,
    pub pending_gpu_readback_buffers: Vec<FNDCGpuReadbackInfo>,
    pub pending_gpu_allocations: u32,
    pub current_gpu_allocation: u32,
    pub curr_buffer_access_counts: i32,
    pub b_warned_about_same_stage_rw: bool,
    pub debug_name: String,
}

impl FNiagaraDataChannelDataProxy {
    /// Create a render-thread proxy initialized from a channel layout.
    pub fn new(
        layout_info: Arc<FNiagaraDataChannelLayoutInfo>,
        b_needs_prev_frame_data: bool,
        debug_name: impl Into<String>,
    ) -> Self {
        let mut gpu_data_set = FNiagaraDataSet::new();
        gpu_data_set.init(
            Some(Arc::new(
                layout_info.get_data_set_compiled_data_gpu().clone(),
            )),
            0,
        );
        Self {
            gpu_data_set,
            curr_frame_data: None,
            curr_frame_count_offset: INDEX_NONE_U32,
            prev_frame_data: None,
            prev_frame_count_offset: INDEX_NONE_U32,
            b_needs_prev_frame_data,
            b_has_pending_cpu_update: false,
            b_retain_gpu_data_if_pending_cpu_update: true,
            layout_info,
            pending_cpu_buffers: Vec::new(),
            current_cpu_buffers: Vec::new(),
            pending_gpu_readback_buffers: Vec::new(),
            pending_gpu_allocations: 0,
            current_gpu_allocation: 0,
            curr_buffer_access_counts: 0,
            b_warned_about_same_stage_rw: false,
            debug_name: debug_name.into(),
        }
    }

    /// Clear previous-frame cached buffer state.
    pub fn reset(&mut self) {
        self.prev_frame_data = None;
        self.prev_frame_count_offset = INDEX_NONE_U32;
    }

    /// Queue CPU-originated buffers for upload on the next render-thread frame.
    pub fn add_buffers_from_cpu(&mut self, buffers: Vec<FNiagaraDataBuffer>) {
        self.pending_cpu_buffers = buffers;
        self.b_has_pending_cpu_update = true;
    }

    /// Accumulate GPU element allocations requested by GPU writers for the next tick.
    pub fn add_gpu_allocation_for_next_tick(&mut self, allocation_count: u32) {
        self.pending_gpu_allocations = self
            .pending_gpu_allocations
            .saturating_add(allocation_count);
    }

    /// Free all GPU instance-count slots owned by this proxy upon removal.
    pub fn on_removed_from_dispatcher(
        &mut self,
        count_manager: &mut FNiagaraGPUInstanceCountManager,
    ) {
        if self.curr_frame_count_offset != INDEX_NONE_U32 {
            count_manager.free_entry(&mut self.curr_frame_count_offset);
        }
        if self.prev_frame_count_offset != INDEX_NONE_U32 {
            count_manager.free_entry(&mut self.prev_frame_count_offset);
        }
        for info in &mut self.pending_gpu_readback_buffers {
            count_manager.free_entry(&mut info.gpu_instance_count_offset);
        }
        self.pending_gpu_readback_buffers.clear();
    }

    /// Prepare current/previous GPU buffers and instance-count slots at render-frame start.
    pub fn begin_frame(&mut self, count_manager: &mut FNiagaraGPUInstanceCountManager) {
        for info in &mut self.pending_gpu_readback_buffers {
            count_manager.free_entry(&mut info.gpu_instance_count_offset);
        }
        self.pending_gpu_readback_buffers.clear();

        if self.b_retain_gpu_data_if_pending_cpu_update {
            if !self.b_has_pending_cpu_update
                && self.current_gpu_allocation == 0
                && self.pending_gpu_allocations == 0
            {
                return;
            }
            if self.b_has_pending_cpu_update {
                self.current_cpu_buffers = std::mem::take(&mut self.pending_cpu_buffers);
            }
        } else {
            self.current_cpu_buffers = std::mem::take(&mut self.pending_cpu_buffers);
        }
        self.b_has_pending_cpu_update = false;

        if self.b_needs_prev_frame_data {
            std::mem::swap(&mut self.prev_frame_data, &mut self.curr_frame_data);
            std::mem::swap(
                &mut self.prev_frame_count_offset,
                &mut self.curr_frame_count_offset,
            );
        }

        let num_from_cpu: u32 = self
            .current_cpu_buffers
            .iter()
            .map(FNiagaraDataBuffer::get_num_instances)
            .sum();
        let total_to_allocate = num_from_cpu.saturating_add(self.pending_gpu_allocations);
        self.current_gpu_allocation = self.pending_gpu_allocations;
        self.pending_gpu_allocations = 0;

        if total_to_allocate == 0 {
            if self.curr_frame_count_offset != INDEX_NONE_U32 {
                count_manager.free_entry(&mut self.curr_frame_count_offset);
            }
            self.curr_frame_data = None;
            return;
        }

        if self.curr_frame_count_offset != INDEX_NONE_U32 {
            count_manager.free_entry(&mut self.curr_frame_count_offset);
        }

        let mut buf = FNiagaraDataBuffer::new(Arc::new(
            self.layout_info.get_data_set_compiled_data_gpu().clone(),
        ));
        buf.allocate(total_to_allocate, false);
        let mut cursor = 0i32;
        for src in &self.current_cpu_buffers {
            let count = src.get_num_instances();
            if count > 0 {
                src.copy_to_unrelated(&mut buf, 0, cursor, count as i32);
                cursor += count as i32;
            }
        }
        buf.set_num_instances(total_to_allocate);
        self.curr_frame_data = Some(buf);

        if !self.b_retain_gpu_data_if_pending_cpu_update {
            self.current_cpu_buffers.clear();
        }

        let offset = count_manager.acquire_entry();
        self.curr_frame_count_offset = offset;
        if num_from_cpu > 0 {
            count_manager.add_instance_count_init_task(offset, num_from_cpu);
        }
    }

    /// Track write access in a simulation stage, detecting same-stage reader conflicts.
    pub fn prepare_for_write_access(&mut self) -> Option<&mut FNiagaraDataBuffer> {
        if self.curr_buffer_access_counts > 0 {
            self.b_warned_about_same_stage_rw = true;
            return None;
        }
        self.curr_buffer_access_counts -= 1;
        self.curr_frame_data.as_mut()
    }

    /// Release one writer from the current stage access counter.
    pub fn end_write_access(&mut self) {
        if self.curr_buffer_access_counts < 0 {
            self.curr_buffer_access_counts += 1;
        }
    }

    /// Track read access to either current-frame or previous-frame GPU data.
    pub fn prepare_for_read_access(
        &mut self,
        b_current_frame: bool,
    ) -> Option<&FNiagaraDataBuffer> {
        if !b_current_frame {
            return self.prev_frame_data.as_ref();
        }
        if self.curr_buffer_access_counts < 0 {
            self.b_warned_about_same_stage_rw = true;
            return None;
        }
        self.curr_buffer_access_counts += 1;
        self.curr_frame_data.as_ref()
    }

    /// Release one current-frame reader from the stage access counter.
    pub fn end_read_access(&mut self, b_current_frame: bool) {
        if b_current_frame && self.curr_buffer_access_counts > 0 {
            self.curr_buffer_access_counts -= 1;
        }
    }

    /// Drain pending GPU readbacks into CPU-bound publish requests at frame end.
    pub fn end_frame(
        &mut self,
        count_manager: &mut FNiagaraGPUInstanceCountManager,
    ) -> Vec<FNiagaraDataChannelDataPublishRequest> {
        debug_assert_eq!(self.curr_buffer_access_counts, 0);
        let mut out = Vec::new();
        for mut info in self.pending_gpu_readback_buffers.drain(..) {
            count_manager.free_entry(&mut info.gpu_instance_count_offset);
            if info.b_publish_to_cpu || info.b_publish_to_game {
                out.push(FNiagaraDataChannelDataPublishRequest {
                    data: Some(info.buffer),
                    game_data: None,
                    b_visible_to_game: info.b_publish_to_game,
                    b_visible_to_cpu_sims: info.b_publish_to_cpu,
                    b_visible_to_gpu_sims: false,
                    lwc_tile: info.lwc_tile,
                    debug_source: "NDC GPU Readback".to_string(),
                });
            }
        }
        out
    }
}

/// Summary produced when consuming queued data-channel publish requests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNDCConsumeResult {
    pub requests_consumed: usize,
    pub b_has_new_data: bool,
    pub b_late_write_detected: bool,
    pub new_game_elements: i32,
}

/// Runtime data storage for one Niagara data-channel partition matching UE `FNiagaraDataChannelData`.
pub struct FNiagaraDataChannelData {
    game_data: FNiagaraDataChannelGameData,
    cpu_sim_data: FNiagaraDataSet,
    prev_cpu_sim_data: Option<FNiagaraDataBuffer>,
    game_data_staging: FNiagaraDataSet,
    publish_requests_for_gpu: Vec<FNiagaraDataChannelDataPublishRequest>,
    rt_proxy: Option<FNiagaraDataChannelDataProxy>,
    publish_requests: Mutex<Vec<FNiagaraDataChannelDataPublishRequest>>,
    publish_requests_from_gpu: Vec<FNiagaraDataChannelDataPublishRequest>,
    lwc_tile: [f32; 3],
    layout_info: Arc<FNiagaraDataChannelLayoutInfo>,
    num_gpu_spawning_readers: i32,
    pending_dest_game_data: [Option<FNiagaraDataChannelGameData>; 8],
    pub b_auto_upload_gpu_spawn_data: bool,
    pub b_enable_accumulated_writes: bool,
}

impl FNiagaraDataChannelData {
    /// Initialize data-channel storage and its render-thread proxy from a channel asset.
    pub fn init(channel: &UNiagaraDataChannel, b_create_rt_proxy: bool) -> Self {
        let layout_info = channel.get_layout_info();
        let game_data = channel.create_game_data();
        let compiled_cpu = Arc::new(layout_info.get_data_set_compiled_data().clone());
        let mut cpu_sim_data = FNiagaraDataSet::new();
        cpu_sim_data.init(Some(Arc::clone(&compiled_cpu)), 1);
        let mut game_data_staging = FNiagaraDataSet::new();
        game_data_staging.init(Some(compiled_cpu), 0);
        let rt_proxy = if b_create_rt_proxy {
            Some(FNiagaraDataChannelDataProxy::new(
                Arc::clone(&layout_info),
                channel.keep_previous_frame_data(),
                format!("{}__GPUData", channel.name),
            ))
        } else {
            None
        };
        Self {
            game_data,
            cpu_sim_data,
            prev_cpu_sim_data: None,
            game_data_staging,
            publish_requests_for_gpu: Vec::new(),
            rt_proxy,
            publish_requests: Mutex::new(Vec::new()),
            publish_requests_from_gpu: Vec::new(),
            lwc_tile: [0.0; 3],
            layout_info,
            num_gpu_spawning_readers: 0,
            pending_dest_game_data: std::array::from_fn(|_| None),
            b_auto_upload_gpu_spawn_data: true,
            b_enable_accumulated_writes: true,
        }
    }

    /// Clear all game, CPU, staging, and pending publish buffers.
    pub fn reset(&mut self) {
        self.publish_requests.lock().clear();
        self.publish_requests_from_gpu.clear();
        self.publish_requests_for_gpu.clear();
        self.prev_cpu_sim_data = None;
        self.game_data.empty();
        self.cpu_sim_data.reset_buffers();
        self.game_data_staging.reset_buffers();
        self.pending_dest_game_data.fill_with(|| None);
        if let Some(proxy) = self.rt_proxy.as_mut() {
            proxy.reset();
        }
    }

    /// Advance frame buffers and ingest GPU readback requests at frame start.
    pub fn begin_frame(&mut self, channel: &UNiagaraDataChannel) {
        self.game_data
            .begin_frame(channel.keep_previous_frame_data());
        if channel.keep_previous_frame_data() {
            self.prev_cpu_sim_data = self
                .cpu_sim_data
                .get_current_data()
                .map(|b| clone_data_buffer(b, self.cpu_sim_data.get_compiled_data()));
        }
        if self.cpu_sim_data.begin_simulate(true).is_ok() {
            let _ = self.cpu_sim_data.end_simulate(true);
        }
        if !self.publish_requests_from_gpu.is_empty() {
            let mut lock = self.publish_requests.lock();
            lock.append(&mut self.publish_requests_from_gpu);
        }
    }

    /// Enqueue a publish request from CPU or game-thread writers.
    pub fn publish(&self, request: FNiagaraDataChannelDataPublishRequest) {
        self.publish_requests.lock().push(request);
    }

    /// Enqueue a GPU readback publish request to be consumed on the next frame start.
    pub fn publish_from_gpu(&mut self, request: FNiagaraDataChannelDataPublishRequest) {
        self.publish_requests_from_gpu.push(request);
    }

    /// Return the bitmask slot index for a Game/CPU/GPU visibility combination.
    fn pending_slot_index(b_game: bool, b_cpu: bool, b_gpu: bool) -> usize {
        (usize::from(b_game)) | (usize::from(b_cpu) << 1) | (usize::from(b_gpu) << 2)
    }

    /// Obtain a batched game-thread buffer for writing `count` elements with the given visibility.
    pub fn get_game_data_for_write_gt(
        &mut self,
        count: i32,
        b_visible_to_game: bool,
        b_visible_to_cpu: bool,
        b_visible_to_gpu: bool,
    ) -> &mut FNiagaraDataChannelGameData {
        let slot_idx =
            Self::pending_slot_index(b_visible_to_game, b_visible_to_cpu, b_visible_to_gpu);
        let need_new = match self.pending_dest_game_data[slot_idx].as_ref() {
            Some(existing) if self.b_enable_accumulated_writes => {
                existing.num() + count > ACCUMULATED_WRITE_MIN_CAPACITY.max(existing.num())
            }
            _ => true,
        };
        if need_new {
            self.flush_pending_game_data(slot_idx);
        }
        let layout = Arc::clone(&self.layout_info);
        let _ = count.max(ACCUMULATED_WRITE_MIN_CAPACITY);
        self.pending_dest_game_data[slot_idx].get_or_insert_with(|| {
            let mut fresh = FNiagaraDataChannelGameData::new(layout);
            fresh.set_num(0);
            fresh
        })
    }

    /// Flush one accumulated game-data visibility bucket into `publish_requests`.
    pub fn flush_pending_game_data(&mut self, index: usize) {
        if let Some(pending) = self
            .pending_dest_game_data
            .get_mut(index)
            .and_then(Option::take)
            && pending.num() > 0
        {
            self.publish(FNiagaraDataChannelDataPublishRequest {
                data: None,
                game_data: Some(pending),
                b_visible_to_game: (index & 1) != 0,
                b_visible_to_cpu_sims: (index & 2) != 0,
                b_visible_to_gpu_sims: (index & 4) != 0,
                lwc_tile: self.lwc_tile,
                debug_source: "Accumulated Pending Game Data".to_string(),
            });
        }
    }

    /// Flush all eight accumulated game-data visibility buckets.
    pub fn flush_all_pending_game_data(&mut self) {
        for idx in 0..self.pending_dest_game_data.len() {
            self.flush_pending_game_data(idx);
        }
    }

    /// Consume queued publish requests at the specified tick group and update Game/CPU/GPU buffers.
    pub fn consume_publish_requests(
        &mut self,
        channel: &UNiagaraDataChannel,
        tick_group: ETickingGroup,
    ) -> FNDCConsumeResult {
        self.flush_all_pending_game_data();
        let requests = {
            let mut lock = self.publish_requests.lock();
            std::mem::take(&mut *lock)
        };
        if requests.is_empty() {
            return FNDCConsumeResult::default();
        }

        let b_late_write_detected = channel.should_enforce_tick_group_read_write_order()
            && !channel.can_write_in_tick_group(tick_group);

        let game_orig = self.game_data.num();
        let cpu_orig = self
            .cpu_sim_data
            .get_current_data()
            .map_or(0, FNiagaraDataBuffer::get_num_instances);
        let gpu_orig = self.publish_requests_for_gpu.len();
        let compiled_cpu = Arc::clone(self.cpu_sim_data.get_compiled_data());

        let mut new_cpu_count = cpu_orig;
        for req in &requests {
            let insts = request_instance_count(req);
            let b_auto_upload = self.b_auto_upload_gpu_spawn_data
                && self.num_gpu_spawning_readers > 0
                && req.b_visible_to_cpu_sims;
            if req.b_visible_to_gpu_sims && !b_auto_upload && insts > 0 {
                if let Some(buf) = req.data.as_ref() {
                    self.publish_requests_for_gpu
                        .push(FNiagaraDataChannelDataPublishRequest {
                            data: Some(clone_data_buffer(buf, &compiled_cpu)),
                            game_data: None,
                            b_visible_to_game: false,
                            b_visible_to_cpu_sims: req.b_visible_to_cpu_sims,
                            b_visible_to_gpu_sims: true,
                            lwc_tile: req.lwc_tile,
                            debug_source: req.debug_source.clone(),
                        });
                } else if req.game_data.is_some()
                    && let Ok(staging) = self.game_data_staging.begin_simulate(true)
                {
                    staging.allocate(insts, false);
                    staging.set_num_instances(insts);
                    let staged_clone = clone_data_buffer(staging, &compiled_cpu);
                    let _ = self.game_data_staging.end_simulate(false);
                    self.publish_requests_for_gpu
                        .push(FNiagaraDataChannelDataPublishRequest {
                            data: Some(staged_clone),
                            game_data: None,
                            b_visible_to_game: false,
                            b_visible_to_cpu_sims: req.b_visible_to_cpu_sims,
                            b_visible_to_gpu_sims: true,
                            lwc_tile: req.lwc_tile,
                            debug_source: req.debug_source.clone(),
                        });
                }
            }
            if req.b_visible_to_cpu_sims {
                new_cpu_count = new_cpu_count.saturating_add(insts);
            }
        }

        if let Ok(dst) = self.cpu_sim_data.begin_simulate(false) {
            let mut cpu_cursor = dst.get_num_instances();
            dst.allocate(new_cpu_count, true);
            for req in &requests {
                if let Some(gd) = req.game_data.as_ref()
                    && gd.num() > 0
                {
                    if req.b_visible_to_game {
                        append_game_data(&mut self.game_data, gd, &self.layout_info);
                    }
                    if req.b_visible_to_cpu_sims {
                        cpu_cursor = cpu_cursor.saturating_add(gd.num() as u32);
                        dst.set_num_instances(cpu_cursor);
                    }
                }
                if let Some(buf) = req.data.as_ref()
                    && buf.get_num_instances() > 0
                {
                    let n = buf.get_num_instances();
                    if req.b_visible_to_game {
                        let _ = self.game_data.append_elements(n as i32);
                    }
                    if req.b_visible_to_cpu_sims {
                        buf.copy_to_unrelated(dst, 0, cpu_cursor as i32, n as i32);
                        cpu_cursor = cpu_cursor.saturating_add(n);
                        dst.set_num_instances(cpu_cursor);
                    }
                }
            }
            let _ = self.cpu_sim_data.end_simulate(true);
        }

        let new_game_elements = self.game_data.num() - game_orig;
        FNDCConsumeResult {
            requests_consumed: requests.len(),
            b_has_new_data: new_cpu_count > cpu_orig
                || self.publish_requests_for_gpu.len() > gpu_orig,
            b_late_write_detected,
            new_game_elements,
        }
    }

    /// Perform final frame consume and push GPU-visible buffers to the render-thread proxy.
    pub fn end_frame(&mut self, channel: &UNiagaraDataChannel) -> FNDCConsumeResult {
        let res = self.consume_publish_requests(channel, ETickingGroup::LastDemotable);
        let compiled_cpu = Arc::clone(self.cpu_sim_data.get_compiled_data());
        if let Some(proxy) = self.rt_proxy.as_mut() {
            let mut buffers_for_gpu = Vec::with_capacity(self.publish_requests_for_gpu.len() + 1);
            let mut total_gpu_instances = 0u32;
            if self.num_gpu_spawning_readers > 0 && self.b_auto_upload_gpu_spawn_data {
                if let Some(cpu) = self.cpu_sim_data.get_current_data()
                    && cpu.get_num_instances() > 0
                {
                    total_gpu_instances += cpu.get_num_instances();
                    buffers_for_gpu.push(clone_data_buffer(cpu, &compiled_cpu));
                }
                for req in &mut self.publish_requests_for_gpu {
                    if !req.b_visible_to_cpu_sims
                        && let Some(buf) = req.data.take()
                        && buf.get_num_instances() > 0
                    {
                        total_gpu_instances += buf.get_num_instances();
                        buffers_for_gpu.push(buf);
                    }
                }
            } else {
                for req in &mut self.publish_requests_for_gpu {
                    if let Some(buf) = req.data.take()
                        && buf.get_num_instances() > 0
                    {
                        total_gpu_instances += buf.get_num_instances();
                        buffers_for_gpu.push(buf);
                    }
                }
            }
            if proxy.b_retain_gpu_data_if_pending_cpu_update || total_gpu_instances > 0 {
                proxy.add_buffers_from_cpu(buffers_for_gpu);
            }
        }
        self.publish_requests_for_gpu.clear();
        res
    }

    /// Return current or previous-frame CPU simulation buffer.
    pub fn get_cpu_data(&self, b_previous_frame: bool) -> Option<&FNiagaraDataBuffer> {
        if b_previous_frame {
            self.prev_cpu_sim_data.as_ref()
        } else {
            self.cpu_sim_data.get_current_data()
        }
    }

    /// Return immutable access to game-thread channel data.
    pub fn get_game_data(&self) -> &FNiagaraDataChannelGameData {
        &self.game_data
    }

    /// Return immutable access to the render-thread proxy, if present.
    pub fn get_rt_proxy(&self) -> Option<&FNiagaraDataChannelDataProxy> {
        self.rt_proxy.as_ref()
    }

    /// Return mutable access to the render-thread proxy, if present.
    pub fn get_rt_proxy_mut(&mut self) -> Option<&mut FNiagaraDataChannelDataProxy> {
        self.rt_proxy.as_mut()
    }

    /// Return compiled dataset layout for the requested simulation target.
    pub fn get_compiled_data(&self, target: ENiagaraSimTarget) -> &FNiagaraDataSetCompiledData {
        match target {
            ENiagaraSimTarget::CPUSim => self.layout_info.get_data_set_compiled_data(),
            ENiagaraSimTarget::GPUComputeSim => self.layout_info.get_data_set_compiled_data_gpu(),
        }
    }

    /// Increment the count of GPU simulations spawning directly from CPU channel data.
    pub fn register_gpu_spawning_reader(&mut self) {
        self.num_gpu_spawning_readers += 1;
    }

    /// Decrement the count of GPU simulations spawning from CPU channel data.
    pub fn unregister_gpu_spawning_reader(&mut self) {
        self.num_gpu_spawning_readers = (self.num_gpu_spawning_readers - 1).max(0);
    }

    /// Set the Large World Coordinates tile associated with this partition.
    pub fn set_lwc_tile(&mut self, tile: [f32; 3]) {
        self.lwc_tile = tile;
    }

    /// Return the Large World Coordinates tile associated with this partition.
    pub fn get_lwc_tile(&self) -> [f32; 3] {
        self.lwc_tile
    }

    /// Verify that this storage layout still matches the owning channel's layout.
    pub fn is_layout_valid(&self, channel: &UNiagaraDataChannel) -> bool {
        Arc::ptr_eq(&self.layout_info, &channel.get_layout_info())
    }

    /// Return true when any Game, CPU, or pending GPU elements exist for the current frame.
    pub fn has_data(&self) -> bool {
        self.game_data.num() > 0
            || self
                .cpu_sim_data
                .get_current_data()
                .is_some_and(|b| b.get_num_instances() > 0)
            || !self.publish_requests_for_gpu.is_empty()
    }
}

/// Clone a CPU Niagara data buffer using its compiled layout.
fn clone_data_buffer(
    src: &FNiagaraDataBuffer,
    compiled: &Arc<FNiagaraDataSetCompiledData>,
) -> FNiagaraDataBuffer {
    let mut dst = FNiagaraDataBuffer::new(Arc::clone(compiled));
    let n = src.get_num_instances();
    if n > 0 {
        dst.allocate(n, false);
        src.copy_to_unrelated(&mut dst, 0, 0, n as i32);
        dst.set_num_instances(n);
    }
    dst
}

/// Return the number of instances carried by a publish request.
fn request_instance_count(req: &FNiagaraDataChannelDataPublishRequest) -> u32 {
    if let Some(gd) = req.game_data.as_ref() {
        return gd.num().max(0) as u32;
    }
    req.data
        .as_ref()
        .map_or(0, FNiagaraDataBuffer::get_num_instances)
}

/// Append all elements from `src` into `dst` preserving per-variable byte buffers.
fn append_game_data(
    dst: &mut FNiagaraDataChannelGameData,
    src: &FNiagaraDataChannelGameData,
    layout: &FNiagaraDataChannelLayoutInfo,
) {
    let count = src.num();
    if count <= 0 {
        return;
    }
    let start = dst.append_elements(count);
    let mut scratch = Vec::new();
    for var in &layout.variables {
        let stride = var.byte_size().max(0) as usize;
        if stride == 0 {
            continue;
        }
        scratch.resize(stride, 0u8);
        for i in 0..count {
            if src.read_bytes(&var.name, i, &mut scratch, false) {
                let _ = dst.write_bytes(&var.name, start + i, &scratch);
            }
        }
    }
}
