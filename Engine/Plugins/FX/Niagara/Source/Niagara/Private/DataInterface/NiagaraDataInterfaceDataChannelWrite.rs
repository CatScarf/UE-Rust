use crate::niagara_data_channel::{
    ETickingGroup, FNiagaraDataChannelGameData, UNiagaraDataChannel,
};

/// Buffer allocation strategy matching UE `ENiagaraDataChannelAllocationMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraDataChannelAllocationMode {
    #[default]
    Static,
    Dynamic,
}

/// Visibility bitflags describing where published writes are delivered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNDIDataChannelPublishTargets {
    pub b_visible_to_game: bool,
    pub b_visible_to_cpu_sims: bool,
    pub b_visible_to_gpu_sims: bool,
}

/// Per-frame snapshot written to SimCache by `UNiagaraDataInterfaceDataChannelWrite`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDIDataChannelWriteSimCacheFrame {
    pub num_elements: i32,
    pub scalars: Vec<(String, Vec<f64>)>,
    pub vectors: Vec<(String, Vec<[f64; 3]>)>,
    pub targets: FNDIDataChannelPublishTargets,
}

/// Intermediate staging buffer written during simulation and published post-tick.
#[derive(Clone, Debug, Default)]
pub struct FNDIDataChannelWriteInstanceData {
    staging: Option<FNiagaraDataChannelGameData>,
    allocated_count: i32,
    written_count: i32,
    pub published_total: u64,
    pub sim_cache_frames: Vec<FNDIDataChannelWriteSimCacheFrame>,
}

impl FNDIDataChannelWriteInstanceData {
    /// Allocate staging storage matching `channel` for up to `capacity` elements.
    pub fn init(&mut self, channel: &UNiagaraDataChannel, capacity: u32) {
        let mut data = channel.create_game_data();
        data.set_num(capacity as i32);
        self.staging = Some(data);
        self.allocated_count = capacity as i32;
        self.written_count = 0;
    }

    /// Return current staging capacity.
    pub fn num_allocated(&self) -> i32 {
        self.allocated_count
    }

    /// Return number of elements appended or written this tick.
    pub fn num_written(&self) -> i32 {
        self.written_count
    }
}

/// Niagara Data Interface writing particle/emitter data into a `UNiagaraDataChannel`.
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceDataChannelWrite {
    pub channel_name: String,
    pub allocation_mode: ENiagaraDataChannelAllocationMode,
    pub allocation_count: u32,
    pub b_publish_to_game: bool,
    pub b_publish_to_cpu: bool,
    pub b_publish_to_gpu: bool,
    pub b_update_destination_data_every_tick: bool,
    pub b_only_write_once_on_subticks: bool,
}

impl Default for UNiagaraDataInterfaceDataChannelWrite {
    /// Construct a writer DI with UE 6 default property values.
    fn default() -> Self {
        Self {
            channel_name: String::new(),
            allocation_mode: ENiagaraDataChannelAllocationMode::Static,
            allocation_count: 0,
            b_publish_to_game: false,
            b_publish_to_cpu: false,
            b_publish_to_gpu: false,
            b_update_destination_data_every_tick: true,
            b_only_write_once_on_subticks: true,
        }
    }
}

impl UNiagaraDataInterfaceDataChannelWrite {
    /// Construct a writer DI targeting `channel_name` with static allocation count.
    pub fn new(channel_name: impl Into<String>, allocation_count: u32) -> Self {
        Self {
            channel_name: channel_name.into(),
            allocation_count,
            b_publish_to_game: true,
            b_publish_to_cpu: true,
            ..Default::default()
        }
    }

    /// Return configured publish target flags.
    pub fn publish_targets(&self) -> FNDIDataChannelPublishTargets {
        FNDIDataChannelPublishTargets {
            b_visible_to_game: self.b_publish_to_game,
            b_visible_to_cpu_sims: self.b_publish_to_cpu,
            b_visible_to_gpu_sims: self.b_publish_to_gpu,
        }
    }

    /// Return whether writes are permitted in `tick_group` for `channel`.
    pub fn can_write_in_tick_group(
        &self,
        channel: &UNiagaraDataChannel,
        tick_group: ETickingGroup,
    ) -> bool {
        channel.can_write_in_tick_group(tick_group)
    }

    /// Prepare staging buffers for a new tick, respecting `b_only_write_once_on_subticks`.
    pub fn pre_simulate_tick(
        &self,
        inst: &mut FNDIDataChannelWriteInstanceData,
        channel: &UNiagaraDataChannel,
    ) {
        let cap = match self.allocation_mode {
            ENiagaraDataChannelAllocationMode::Static => self.allocation_count,
            ENiagaraDataChannelAllocationMode::Dynamic => self.allocation_count.max(16),
        };
        inst.init(channel, cap);
    }

    /// Append one entry to the staging buffer, returning its index if within bounds.
    pub fn append_entry(
        &self,
        inst: &mut FNDIDataChannelWriteInstanceData,
        is_last_subtick: bool,
    ) -> Option<i32> {
        if self.b_only_write_once_on_subticks && !is_last_subtick {
            return None;
        }
        if inst.written_count >= inst.allocated_count {
            if self.allocation_mode == ENiagaraDataChannelAllocationMode::Dynamic {
                let next_cap = (inst.allocated_count * 2).max(16);
                if let Some(staging) = &mut inst.staging {
                    staging.set_num(next_cap);
                }
                inst.allocated_count = next_cap;
            } else {
                return None;
            }
        }
        let idx = inst.written_count;
        inst.written_count += 1;
        Some(idx)
    }

    /// Write a scalar double attribute at `index` in the staging buffer.
    pub fn write_double(
        &self,
        inst: &mut FNDIDataChannelWriteInstanceData,
        var: &str,
        index: i32,
        value: f64,
    ) -> bool {
        if index < 0 || index >= inst.allocated_count {
            return false;
        }
        if index >= inst.written_count {
            inst.written_count = index + 1;
        }
        inst.staging
            .as_mut()
            .is_some_and(|s| s.write_double(var, index, value))
    }

    /// Write a 3D vector attribute at `index` in the staging buffer.
    pub fn write_vector(
        &self,
        inst: &mut FNDIDataChannelWriteInstanceData,
        var: &str,
        index: i32,
        value: [f64; 3],
    ) -> bool {
        if index < 0 || index >= inst.allocated_count {
            return false;
        }
        if index >= inst.written_count {
            inst.written_count = index + 1;
        }
        inst.staging
            .as_mut()
            .is_some_and(|s| s.write_vector(var, index, value))
    }

    /// Publish all staged entries into `destination` game-thread data post-simulate.
    pub fn post_simulate_publish(
        &self,
        inst: &mut FNDIDataChannelWriteInstanceData,
        channel: &UNiagaraDataChannel,
        destination: &mut FNiagaraDataChannelGameData,
    ) -> i32 {
        let count = inst.written_count;
        if count <= 0 || !(self.b_publish_to_game || self.b_publish_to_cpu || self.b_publish_to_gpu)
        {
            return 0;
        }
        let Some(staging) = &inst.staging else {
            return 0;
        };
        let dst_start = destination.append_elements(count);
        for var in channel.get_variables() {
            let elem_bytes = var.byte_size().max(0) as usize;
            let mut scratch = vec![0u8; elem_bytes];
            for i in 0..count {
                if staging.read_bytes(&var.name, i, &mut scratch, false) {
                    destination.write_bytes(&var.name, dst_start + i, &scratch);
                }
            }
        }
        inst.published_total += count as u64;
        inst.written_count = 0;
        count
    }

    /// Capture the current staged entries into `inst.sim_cache_frames`.
    pub fn capture_sim_cache_frame(
        &self,
        inst: &mut FNDIDataChannelWriteInstanceData,
        channel: &UNiagaraDataChannel,
    ) {
        let count = inst.written_count;
        let mut scalars = Vec::new();
        let mut vectors = Vec::new();
        if let Some(staging) = &inst.staging {
            for var in channel.get_variables() {
                if var.byte_size() == 8 {
                    let vals = (0..count)
                        .map(|i| staging.read_double(&var.name, i, false).unwrap_or(0.0))
                        .collect();
                    scalars.push((var.name.clone(), vals));
                } else if var.byte_size() == 24 {
                    let vals = (0..count)
                        .map(|i| staging.read_vector(&var.name, i, false).unwrap_or([0.0; 3]))
                        .collect();
                    vectors.push((var.name.clone(), vals));
                }
            }
        }
        inst.sim_cache_frames
            .push(FNDIDataChannelWriteSimCacheFrame {
                num_elements: count,
                scalars,
                vectors,
                targets: self.publish_targets(),
            });
    }
}
