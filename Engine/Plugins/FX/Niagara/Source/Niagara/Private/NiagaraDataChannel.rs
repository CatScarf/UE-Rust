use std::sync::Arc;

use crate::compiled_data::{
    ENiagaraSimTarget, FNiagaraDataSetCompiledData, FNiagaraDataSetID, FNiagaraTypeLayoutInfo,
    FNiagaraVariableBase,
};
use crate::data_channel_variable_buffer::FNiagaraDataChannelVariableBuffer;
use crate::niagara_data_channel_common::FNiagaraDataChannelUpdateContext;
use crate::niagara_data_channel_variable::{FNiagaraDataChannelVariable, FNiagaraTypeDefinition};

/// Engine tick group ordering used for data-channel read/write synchronization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ETickingGroup {
    #[default]
    PrePhysics = 0,
    StartPhysics = 1,
    DuringPhysics = 2,
    EndPhysics = 3,
    PostPhysics = 4,
    PostUpdateWork = 5,
    LastDemotable = 6,
}

/// Access mode requested by a data-channel caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraResourceAccess {
    #[default]
    ReadOnly,
    WriteOnly,
    ReadWrite,
}

/// Named channel variable combining variable identifier and type definition.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataChannelNamedVariable {
    pub name: String,
    pub variable: FNiagaraDataChannelVariable,
}

impl FNiagaraDataChannelNamedVariable {
    /// Create a named data-channel variable with automatic type conversion.
    pub fn new(name: impl Into<String>, type_definition: FNiagaraTypeDefinition) -> Self {
        let mut variable = FNiagaraDataChannelVariable {
            type_definition,
            version: 0,
        };
        variable.fix_up_loaded_type();
        Self {
            name: name.into(),
            variable,
        }
    }

    /// Return the byte size of one element of this variable in game-thread storage.
    pub fn byte_size(&self) -> i32 {
        type_byte_size(self.variable.type_definition)
    }

    /// Return the component layout used in Niagara simulation datasets.
    pub fn type_layout(&self) -> FNiagaraTypeLayoutInfo {
        type_layout_info(self.variable.type_definition)
    }
}

/// Return byte size for one game-thread data-channel variable element.
fn type_byte_size(ty: FNiagaraTypeDefinition) -> i32 {
    match ty {
        FNiagaraTypeDefinition::Float => 4,
        FNiagaraTypeDefinition::Double => 8,
        FNiagaraTypeDefinition::Vec2 => 8,
        FNiagaraTypeDefinition::Vector2D => 16,
        FNiagaraTypeDefinition::Vec3 => 12,
        FNiagaraTypeDefinition::Vector => 24,
        FNiagaraTypeDefinition::Vec4 | FNiagaraTypeDefinition::Quat => 16,
        FNiagaraTypeDefinition::Vector4 => 32,
        FNiagaraTypeDefinition::Half => 2,
        FNiagaraTypeDefinition::Matrix4 => 64,
        _ => 4,
    }
}

/// Return simulation dataset component counts for one data-channel variable type.
fn type_layout_info(ty: FNiagaraTypeDefinition) -> FNiagaraTypeLayoutInfo {
    match ty {
        FNiagaraTypeDefinition::Float | FNiagaraTypeDefinition::Double => FNiagaraTypeLayoutInfo {
            float_components: 1,
            int32_components: 0,
            half_components: 0,
        },
        FNiagaraTypeDefinition::Vec2 | FNiagaraTypeDefinition::Vector2D => FNiagaraTypeLayoutInfo {
            float_components: 2,
            int32_components: 0,
            half_components: 0,
        },
        FNiagaraTypeDefinition::Vec3 | FNiagaraTypeDefinition::Vector => FNiagaraTypeLayoutInfo {
            float_components: 3,
            int32_components: 0,
            half_components: 0,
        },
        FNiagaraTypeDefinition::Vec4
        | FNiagaraTypeDefinition::Vector4
        | FNiagaraTypeDefinition::Quat => FNiagaraTypeLayoutInfo {
            float_components: 4,
            int32_components: 0,
            half_components: 0,
        },
        FNiagaraTypeDefinition::Half => FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 0,
            half_components: 1,
        },
        FNiagaraTypeDefinition::Matrix4 => FNiagaraTypeLayoutInfo {
            float_components: 16,
            int32_components: 0,
            half_components: 0,
        },
        _ => FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 1,
            half_components: 0,
        },
    }
}

/// Compiled layout info shared between game-thread and simulation datasets for a channel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraDataChannelLayoutInfo {
    pub variables: Vec<FNiagaraDataChannelNamedVariable>,
    pub compiled_data_cpu: FNiagaraDataSetCompiledData,
    pub compiled_data_gpu: FNiagaraDataSetCompiledData,
}

impl FNiagaraDataChannelLayoutInfo {
    /// Build CPU and GPU compiled layouts from a channel's variable definitions.
    pub fn build(channel_name: &str, variables: &[FNiagaraDataChannelNamedVariable]) -> Self {
        let mut cpu = FNiagaraDataSetCompiledData {
            id: FNiagaraDataSetID {
                name: channel_name.to_string(),
            },
            sim_target: ENiagaraSimTarget::CPUSim,
            ..Default::default()
        };
        let mut gpu = FNiagaraDataSetCompiledData {
            id: FNiagaraDataSetID {
                name: format!("{channel_name}_GPU"),
            },
            sim_target: ENiagaraSimTarget::GPUComputeSim,
            ..Default::default()
        };
        for var in variables {
            let base = FNiagaraVariableBase {
                name: var.name.clone(),
                type_name: format!("{:?}", var.variable.type_definition),
                layout_info: var.type_layout(),
            };
            cpu.variables.push(base.clone());
            gpu.variables.push(base);
        }
        cpu.build_layout();
        gpu.build_layout();
        Self {
            variables: variables.to_vec(),
            compiled_data_cpu: cpu,
            compiled_data_gpu: gpu,
        }
    }

    /// Return the CPU compiled dataset layout.
    pub fn get_data_set_compiled_data(&self) -> &FNiagaraDataSetCompiledData {
        &self.compiled_data_cpu
    }

    /// Return the GPU compiled dataset layout.
    pub fn get_data_set_compiled_data_gpu(&self) -> &FNiagaraDataSetCompiledData {
        &self.compiled_data_gpu
    }

    /// Find the index of a variable by name.
    pub fn find_variable_index(&self, name: &str) -> Option<usize> {
        self.variables.iter().position(|v| v.name == name)
    }
}

/// Game-thread payload container storing per-variable byte buffers for a data channel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraDataChannelGameData {
    layout: Arc<FNiagaraDataChannelLayoutInfo>,
    variable_buffers: Vec<FNiagaraDataChannelVariableBuffer>,
    num_elements: i32,
    prev_num_elements: i32,
}

impl FNiagaraDataChannelGameData {
    /// Construct game-thread buffers matching the given channel layout.
    pub fn new(layout: Arc<FNiagaraDataChannelLayoutInfo>) -> Self {
        let variable_buffers = layout
            .variables
            .iter()
            .map(|v| {
                let mut buf = FNiagaraDataChannelVariableBuffer::new();
                buf.init_with_size(v.byte_size());
                buf
            })
            .collect();
        Self {
            layout,
            variable_buffers,
            num_elements: 0,
            prev_num_elements: 0,
        }
    }

    /// Advance current buffers to previous frame and clear current data.
    pub fn begin_frame(&mut self, b_keep_previous: bool) {
        self.prev_num_elements = if b_keep_previous {
            self.num_elements
        } else {
            0
        };
        self.num_elements = 0;
        for buf in &mut self.variable_buffers {
            buf.begin_frame(b_keep_previous);
        }
    }

    /// Resize current frame storage to hold `num` elements across all variables.
    pub fn set_num(&mut self, num: i32) {
        let clamped = num.max(0);
        self.num_elements = clamped;
        for buf in &mut self.variable_buffers {
            buf.set_num(clamped);
        }
    }

    /// Append `count` zeroed elements and return the starting element index.
    pub fn append_elements(&mut self, count: i32) -> i32 {
        let start = self.num_elements;
        let next = start.saturating_add(count.max(0));
        self.set_num(next);
        start
    }

    /// Return current frame element count.
    pub fn num(&self) -> i32 {
        self.num_elements
    }

    /// Return previous frame element count.
    pub fn prev_num(&self) -> i32 {
        self.prev_num_elements
    }

    /// Write raw bytes for a named variable at `index`.
    pub fn write_bytes(&mut self, var_name: &str, index: i32, data: &[u8]) -> bool {
        let Some(var_idx) = self.layout.find_variable_index(var_name) else {
            return false;
        };
        self.variable_buffers[var_idx].write_bytes(index, data)
    }

    /// Read raw bytes for a named variable at `index` from current or previous frame.
    pub fn read_bytes(
        &self,
        var_name: &str,
        index: i32,
        out_data: &mut [u8],
        b_previous_frame: bool,
    ) -> bool {
        let Some(var_idx) = self.layout.find_variable_index(var_name) else {
            out_data.fill(0);
            return false;
        };
        self.variable_buffers[var_idx].read_bytes(index, out_data, b_previous_frame)
    }

    /// Write a scalar `f64` value to a named double variable at `index`.
    pub fn write_double(&mut self, var_name: &str, index: i32, value: f64) -> bool {
        self.write_bytes(var_name, index, &value.to_le_bytes())
    }

    /// Read a scalar `f64` value from a named double variable at `index`.
    pub fn read_double(&self, var_name: &str, index: i32, b_previous_frame: bool) -> Option<f64> {
        let mut bytes = [0u8; 8];
        if self.read_bytes(var_name, index, &mut bytes, b_previous_frame) {
            Some(f64::from_le_bytes(bytes))
        } else {
            None
        }
    }

    /// Write a 3D `f64` vector value to a named vector variable at `index`.
    pub fn write_vector(&mut self, var_name: &str, index: i32, value: [f64; 3]) -> bool {
        let mut bytes = [0u8; 24];
        bytes[0..8].copy_from_slice(&value[0].to_le_bytes());
        bytes[8..16].copy_from_slice(&value[1].to_le_bytes());
        bytes[16..24].copy_from_slice(&value[2].to_le_bytes());
        self.write_bytes(var_name, index, &bytes)
    }

    /// Read a 3D `f64` vector value from a named vector variable at `index`.
    pub fn read_vector(
        &self,
        var_name: &str,
        index: i32,
        b_previous_frame: bool,
    ) -> Option<[f64; 3]> {
        let mut bytes = [0u8; 24];
        if !self.read_bytes(var_name, index, &mut bytes, b_previous_frame) {
            return None;
        }
        let mut out = [0.0f64; 3];
        for (dst, chunk) in out.iter_mut().zip(bytes.as_chunks::<8>().0.iter()) {
            *dst = f64::from_le_bytes(*chunk);
        }
        Some(out)
    }

    /// Release all game-thread buffer memory.
    pub fn empty(&mut self) {
        self.num_elements = 0;
        self.prev_num_elements = 0;
        for buf in &mut self.variable_buffers {
            buf.empty();
        }
    }
}

/// Stable identifier for a data-channel asset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FNiagaraDataChannelId(pub u64);

/// Niagara Data Channel definition holding payload schema and frame-ordering rules.
#[derive(Clone, Debug)]
pub struct UNiagaraDataChannel {
    pub id: FNiagaraDataChannelId,
    pub name: String,
    pub channel_variables: Vec<FNiagaraDataChannelNamedVariable>,
    pub b_keep_previous_frame_data: bool,
    pub b_enforce_tick_group_read_write_order: bool,
    pub final_write_tick_group: ETickingGroup,
    pub b_verbose_logging: bool,
    pub version_hash: u64,
    layout_info: Option<Arc<FNiagaraDataChannelLayoutInfo>>,
}

impl Default for UNiagaraDataChannel {
    /// Create a default Niagara data channel matching UE 6 property defaults.
    fn default() -> Self {
        Self {
            id: FNiagaraDataChannelId(0),
            name: String::new(),
            channel_variables: Vec::new(),
            b_keep_previous_frame_data: true,
            b_enforce_tick_group_read_write_order: false,
            final_write_tick_group: ETickingGroup::EndPhysics,
            b_verbose_logging: false,
            version_hash: 0,
            layout_info: None,
        }
    }
}

impl UNiagaraDataChannel {
    /// Construct a named data channel with an initial variable list.
    pub fn new(
        id: u64,
        name: impl Into<String>,
        variables: Vec<FNiagaraDataChannelNamedVariable>,
    ) -> Self {
        let mut channel = Self {
            id: FNiagaraDataChannelId(id),
            name: name.into(),
            channel_variables: variables,
            ..Default::default()
        };
        channel.post_load();
        channel
    }

    /// Finalize variable types, version hash, and compiled layout info on load.
    pub fn post_load(&mut self) {
        for var in &mut self.channel_variables {
            var.variable.fix_up_loaded_type();
        }
        self.version_hash = self.compute_version_hash();
        let layout = FNiagaraDataChannelLayoutInfo::build(&self.name, &self.channel_variables);
        self.layout_info = Some(Arc::new(layout));
    }

    /// Compute a deterministic hash over channel variable names and types.
    fn compute_version_hash(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for var in &self.channel_variables {
            for b in var.name.as_bytes() {
                hash ^= u64::from(*b);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
            hash ^= var.variable.type_definition as u64;
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash
    }

    /// Return the channel's variable definitions.
    pub fn get_variables(&self) -> &[FNiagaraDataChannelNamedVariable] {
        &self.channel_variables
    }

    /// Return whether previous frame data is retained across frames.
    pub fn keep_previous_frame_data(&self) -> bool {
        self.b_keep_previous_frame_data
    }

    /// Return whether tick-group read/write ordering is enforced.
    pub fn should_enforce_tick_group_read_write_order(&self) -> bool {
        self.b_enforce_tick_group_read_write_order
    }

    /// Return the final tick group allowed for writes when ordering is enforced.
    pub fn get_final_write_tick_group(&self) -> ETickingGroup {
        self.final_write_tick_group
    }

    /// Return whether a write is permitted during `tick_group`.
    pub fn can_write_in_tick_group(&self, tick_group: ETickingGroup) -> bool {
        !self.b_enforce_tick_group_read_write_order || tick_group <= self.final_write_tick_group
    }

    /// Return whether a same-frame read is permitted during `tick_group`.
    pub fn can_read_current_frame_in_tick_group(&self, tick_group: ETickingGroup) -> bool {
        !self.b_enforce_tick_group_read_write_order || tick_group > self.final_write_tick_group
    }

    /// Return cached layout info, building it lazily if needed.
    pub fn get_layout_info(&self) -> Arc<FNiagaraDataChannelLayoutInfo> {
        if let Some(info) = &self.layout_info {
            Arc::clone(info)
        } else {
            Arc::new(FNiagaraDataChannelLayoutInfo::build(
                &self.name,
                &self.channel_variables,
            ))
        }
    }

    /// Allocate a fresh game-thread data payload matching this channel.
    pub fn create_game_data(&self) -> FNiagaraDataChannelGameData {
        FNiagaraDataChannelGameData::new(self.get_layout_info())
    }

    /// Return whether this channel has a valid layout matching all channel variables.
    pub fn is_valid(&self) -> bool {
        let Some(info) = &self.layout_info else {
            return false;
        };
        let n = self.channel_variables.len();
        n > 0
            && info.get_data_set_compiled_data().variables.len() == n
            && info.get_data_set_compiled_data_gpu().variables.len() == n
    }
}

/// Runtime handler interface implemented by data-channel routing strategies.
pub trait INiagaraDataChannelHandler {
    /// Initialize handler state for `channel`.
    fn init(&mut self, channel: Arc<UNiagaraDataChannel>);

    /// Release handler state and clear buffers.
    fn cleanup(&mut self);

    /// Perform start-of-frame bookkeeping and frame-buffer swap.
    fn begin_frame(&mut self, delta_seconds: f32);

    /// Perform per-tick-group processing.
    fn tick(&mut self, delta_seconds: f32, tick_group: ETickingGroup);

    /// Perform end-of-frame bookkeeping.
    fn end_frame(&mut self, delta_seconds: f32);

    /// Return total begin-frame calls processed (for runtime diagnostics).
    fn frame_count(&self) -> u64;

    /// Return total tick-group calls processed.
    fn tick_count(&self) -> u64;

    /// Access the underlying global game data if this handler exposes a single payload.
    fn game_data(&self) -> Option<&FNiagaraDataChannelGameData>;

    /// Mutably access the underlying global game data if this handler exposes a single payload.
    fn game_data_mut(&mut self) -> Option<&mut FNiagaraDataChannelGameData>;
}

/// Default single-bucket runtime handler for global Niagara Data Channels.
#[derive(Default)]
pub struct FNiagaraDataChannelHandlerGlobal {
    channel: Option<Arc<UNiagaraDataChannel>>,
    data: Option<FNiagaraDataChannelGameData>,
    last_update: FNiagaraDataChannelUpdateContext,
    frames: u64,
    ticks: u64,
}

impl FNiagaraDataChannelHandlerGlobal {
    /// Construct a new uninitialized global data-channel handler.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a publish update range on this handler.
    pub fn record_publish(&mut self, first_index: i32, count: i32) {
        self.last_update = FNiagaraDataChannelUpdateContext::new(
            None,
            first_index,
            first_index + count.saturating_sub(1),
            count,
        );
    }

    /// Return the most recent publish update context.
    pub fn last_update(&self) -> &FNiagaraDataChannelUpdateContext {
        &self.last_update
    }
}

impl INiagaraDataChannelHandler for FNiagaraDataChannelHandlerGlobal {
    /// Initialize the global handler from its owning channel definition.
    fn init(&mut self, channel: Arc<UNiagaraDataChannel>) {
        self.data = Some(channel.create_game_data());
        self.channel = Some(channel);
        self.frames = 0;
        self.ticks = 0;
    }

    /// Tear down the handler and release game data buffers.
    fn cleanup(&mut self) {
        if let Some(data) = &mut self.data {
            data.empty();
        }
        self.data = None;
        self.channel = None;
    }

    /// Advance the global payload to a new frame.
    fn begin_frame(&mut self, _delta_seconds: f32) {
        let keep_prev = self
            .channel
            .as_ref()
            .is_some_and(|c| c.keep_previous_frame_data());
        if let Some(data) = &mut self.data {
            data.begin_frame(keep_prev);
        }
        self.frames += 1;
    }

    /// Advance one tick group.
    fn tick(&mut self, _delta_seconds: f32, _tick_group: ETickingGroup) {
        self.ticks += 1;
    }

    /// Finalize the current frame.
    fn end_frame(&mut self, _delta_seconds: f32) {}

    /// Return total processed frames.
    fn frame_count(&self) -> u64 {
        self.frames
    }

    /// Return total processed tick-group invocations.
    fn tick_count(&self) -> u64 {
        self.ticks
    }

    /// Return read-only access to the global game-thread data payload.
    fn game_data(&self) -> Option<&FNiagaraDataChannelGameData> {
        self.data.as_ref()
    }

    /// Return mutable access to the global game-thread data payload.
    fn game_data_mut(&mut self) -> Option<&mut FNiagaraDataChannelGameData> {
        self.data.as_mut()
    }
}
