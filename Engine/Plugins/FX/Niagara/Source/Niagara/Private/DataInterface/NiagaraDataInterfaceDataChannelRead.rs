use crate::niagara_data_channel::{
    ETickingGroup, FNiagaraDataChannelGameData, UNiagaraDataChannel,
};

/// Spawn count mode matching UE `ENDIDataChannelSpawnMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDIDataChannelSpawnMode {
    #[default]
    Override,
    Accumulate,
    None,
}

/// Spawn count scale mode matching UE `ENDIDataChannelSpawnScaleMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDIDataChannelSpawnScaleMode {
    #[default]
    Override,
    Scale,
}

/// Conditional comparison operator used by `spawn_conditional`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENDIDataChannelSpawnConditionOp {
    #[default]
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

/// Condition predicate passed to `spawn_conditional`.
#[derive(Clone, Copy, Debug)]
pub struct FNDIDataChannelSpawnCondition<'a> {
    pub variable: &'a str,
    pub op: ENDIDataChannelSpawnConditionOp,
    pub threshold: f64,
}

/// Per-element spawn request emitted by a Data Channel Reader DI.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNDIDataChannelSpawnEntry {
    pub ndc_index: i32,
    pub spawn_count: u32,
    pub spawn_group: i32,
}

/// Resolved spawn info returned to particle spawn scripts via `get_ndc_spawn_info`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNDIDataChannelSpawnInfo {
    pub ndc_index: i32,
    pub exec_index_within_ndc: u32,
    pub total_spawns_for_ndc: u32,
}

/// Per-instance runtime state for `UNiagaraDataInterfaceDataChannelRead`.
#[derive(Clone, Debug, Default)]
pub struct FNDIDataChannelReadInstanceData {
    pub spawn_entries: Vec<FNDIDataChannelSpawnEntry>,
    pub spawn_scale: f32,
    pub has_spawn_scale: bool,
    pub consume_cursor: i32,
    pub b_ignore_subtick: bool,
}

impl FNDIDataChannelReadInstanceData {
    /// Reset per-tick spawn accumulation and consume cursor.
    pub fn reset_tick(&mut self) {
        self.spawn_entries.clear();
        self.spawn_scale = 1.0;
        self.has_spawn_scale = false;
        self.consume_cursor = 0;
    }

    /// Return total particles scheduled to spawn across all NDC entries this tick.
    pub fn total_spawn_count(&self) -> u32 {
        let raw: u32 = self
            .spawn_entries
            .iter()
            .fold(0u32, |acc, e| acc.saturating_add(e.spawn_count));
        if self.has_spawn_scale {
            ((raw as f32) * self.spawn_scale.max(0.0)).round() as u32
        } else {
            raw
        }
    }

    /// Map a global particle spawn execution index to its originating NDC element.
    pub fn get_ndc_spawn_info(&self, global_exec_index: u32) -> Option<FNDIDataChannelSpawnInfo> {
        let mut cursor = 0u32;
        for entry in &self.spawn_entries {
            let scaled = if self.has_spawn_scale {
                ((entry.spawn_count as f32) * self.spawn_scale.max(0.0)).round() as u32
            } else {
                entry.spawn_count
            };
            if global_exec_index < cursor.saturating_add(scaled) {
                return Some(FNDIDataChannelSpawnInfo {
                    ndc_index: entry.ndc_index,
                    exec_index_within_ndc: global_exec_index - cursor,
                    total_spawns_for_ndc: scaled,
                });
            }
            cursor = cursor.saturating_add(scaled);
        }
        None
    }
}

/// Niagara Data Interface reading payloads and driving spawns from a `UNiagaraDataChannel`.
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceDataChannelRead {
    pub channel_name: String,
    pub b_auto_link_to_spawning_ndc: bool,
    pub b_read_current_frame: bool,
    pub b_update_source_data_every_tick: bool,
    pub b_override_spawn_group_to_data_channel_index: bool,
    pub b_only_spawn_once_on_subticks: bool,
}

impl Default for UNiagaraDataInterfaceDataChannelRead {
    /// Construct a reader DI with UE 6 default property values.
    fn default() -> Self {
        Self {
            channel_name: String::new(),
            b_auto_link_to_spawning_ndc: true,
            b_read_current_frame: false,
            b_update_source_data_every_tick: true,
            b_override_spawn_group_to_data_channel_index: false,
            b_only_spawn_once_on_subticks: true,
        }
    }
}

impl UNiagaraDataInterfaceDataChannelRead {
    /// Create a reader DI bound to `channel_name`.
    pub fn new(channel_name: impl Into<String>, b_read_current_frame: bool) -> Self {
        Self {
            channel_name: channel_name.into(),
            b_read_current_frame,
            ..Default::default()
        }
    }

    /// Calculate required tick group when tick-group read/write ordering is enforced.
    pub fn calculate_tick_group(&self, channel: &UNiagaraDataChannel) -> ETickingGroup {
        if self.b_read_current_frame && channel.should_enforce_tick_group_read_write_order() {
            match channel.get_final_write_tick_group() {
                ETickingGroup::PrePhysics => ETickingGroup::StartPhysics,
                ETickingGroup::StartPhysics => ETickingGroup::DuringPhysics,
                ETickingGroup::DuringPhysics => ETickingGroup::EndPhysics,
                ETickingGroup::EndPhysics => ETickingGroup::PostPhysics,
                ETickingGroup::PostPhysics => ETickingGroup::PostUpdateWork,
                ETickingGroup::PostUpdateWork | ETickingGroup::LastDemotable => {
                    ETickingGroup::LastDemotable
                }
            }
        } else {
            ETickingGroup::PrePhysics
        }
    }

    /// Return element count visible to this reader from `data`.
    pub fn num(&self, data: &FNiagaraDataChannelGameData) -> i32 {
        if self.b_read_current_frame {
            data.num()
        } else {
            data.prev_num()
        }
    }

    /// Read a scalar double attribute at `index` from current or previous frame.
    pub fn read_double(
        &self,
        data: &FNiagaraDataChannelGameData,
        var: &str,
        index: i32,
    ) -> Option<f64> {
        data.read_double(var, index, !self.b_read_current_frame)
    }

    /// Read a 3D vector attribute at `index` from current or previous frame.
    pub fn read_vector(
        &self,
        data: &FNiagaraDataChannelGameData,
        var: &str,
        index: i32,
    ) -> Option<[f64; 3]> {
        data.read_vector(var, index, !self.b_read_current_frame)
    }

    /// Atomically consume the next unread index and read its scalar double attribute.
    pub fn consume_double(
        &self,
        inst: &mut FNDIDataChannelReadInstanceData,
        data: &FNiagaraDataChannelGameData,
        var: &str,
    ) -> Option<(i32, f64)> {
        let count = self.num(data);
        if inst.consume_cursor >= count {
            return None;
        }
        let idx = inst.consume_cursor;
        inst.consume_cursor += 1;
        let val = self.read_double(data, var, idx)?;
        Some((idx, val))
    }

    /// Schedule spawns directly for every NDC entry using `spawn_count_per_entry`.
    pub fn spawn_direct(
        &self,
        inst: &mut FNDIDataChannelReadInstanceData,
        data: &FNiagaraDataChannelGameData,
        spawn_count_per_entry: u32,
        mode: ENDIDataChannelSpawnMode,
        is_last_subtick: bool,
    ) {
        if mode == ENDIDataChannelSpawnMode::None
            || (self.b_only_spawn_once_on_subticks && !is_last_subtick)
        {
            return;
        }
        if mode == ENDIDataChannelSpawnMode::Override {
            inst.spawn_entries.clear();
        }
        let count = self.num(data);
        for ndc_index in 0..count {
            let spawn_group = if self.b_override_spawn_group_to_data_channel_index {
                ndc_index
            } else {
                0
            };
            inst.spawn_entries.push(FNDIDataChannelSpawnEntry {
                ndc_index,
                spawn_count: spawn_count_per_entry,
                spawn_group,
            });
        }
    }

    /// Schedule spawns only for NDC entries whose scalar variable passes `condition`.
    pub fn spawn_conditional(
        &self,
        inst: &mut FNDIDataChannelReadInstanceData,
        data: &FNiagaraDataChannelGameData,
        condition: FNDIDataChannelSpawnCondition<'_>,
        spawn_count_per_entry: u32,
        mode: ENDIDataChannelSpawnMode,
    ) {
        if mode == ENDIDataChannelSpawnMode::None {
            return;
        }
        if mode == ENDIDataChannelSpawnMode::Override {
            inst.spawn_entries.clear();
        }
        let count = self.num(data);
        for ndc_index in 0..count {
            let Some(val) = self.read_double(data, condition.variable, ndc_index) else {
                continue;
            };
            let matches = match condition.op {
                ENDIDataChannelSpawnConditionOp::Equal => (val - condition.threshold).abs() <= 1e-6,
                ENDIDataChannelSpawnConditionOp::NotEqual => {
                    (val - condition.threshold).abs() > 1e-6
                }
                ENDIDataChannelSpawnConditionOp::Less => val < condition.threshold,
                ENDIDataChannelSpawnConditionOp::LessOrEqual => val <= condition.threshold,
                ENDIDataChannelSpawnConditionOp::Greater => val > condition.threshold,
                ENDIDataChannelSpawnConditionOp::GreaterOrEqual => val >= condition.threshold,
            };
            if matches {
                let spawn_group = if self.b_override_spawn_group_to_data_channel_index {
                    ndc_index
                } else {
                    0
                };
                inst.spawn_entries.push(FNDIDataChannelSpawnEntry {
                    ndc_index,
                    spawn_count: spawn_count_per_entry,
                    spawn_group,
                });
            }
        }
    }

    /// Apply a spawn count scale factor using Override or multiplicative Scale semantics.
    pub fn scale_spawn_count(
        &self,
        inst: &mut FNDIDataChannelReadInstanceData,
        scale: f32,
        mode: ENDIDataChannelSpawnScaleMode,
    ) {
        let clamped = scale.max(0.0);
        match mode {
            ENDIDataChannelSpawnScaleMode::Override => {
                inst.spawn_scale = clamped;
                inst.has_spawn_scale = true;
            }
            ENDIDataChannelSpawnScaleMode::Scale => {
                if inst.has_spawn_scale {
                    inst.spawn_scale *= clamped;
                } else {
                    inst.spawn_scale = clamped;
                    inst.has_spawn_scale = true;
                }
            }
        }
    }
}
