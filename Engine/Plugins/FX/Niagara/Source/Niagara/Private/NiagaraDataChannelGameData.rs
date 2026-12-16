use crate::compiled_data::FNiagaraDataSetCompiledData;
use crate::dataset::FNiagaraDataBuffer;
use crate::niagara_types::FNiagaraLWCConverter;
use hashbrown::HashMap;

/// Variable storage type supported inside `FNiagaraDataChannelGameDataBuffer`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ENDCGameDataVarType {
    Double,
    Float,
    Vec2D,
    Vec3D,
    Position,
    Vec4D,
    QuatD,
    Color,
    Int32,
    Enum,
    Bool,
    Half,
    NiagaraID,
    SpawnInfo,
}

impl ENDCGameDataVarType {
    /// Return the byte size of one element in game-thread storage.
    pub fn game_byte_size(self) -> usize {
        match self {
            Self::Double => 8,
            Self::Float | Self::Int32 | Self::Enum | Self::Bool => 4,
            Self::Half => 2,
            Self::Vec2D => 16,
            Self::Vec3D | Self::Position => 24,
            Self::Vec4D | Self::QuatD => 32,
            Self::Color | Self::SpawnInfo => 16,
            Self::NiagaraID => 8,
        }
    }
}

/// Variable schema entry for game-thread data channel buffers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FNDCGameDataVarDesc {
    pub name: String,
    pub var_type: ENDCGameDataVarType,
}

/// Per-variable double-buffered raw byte storage matching `FNiagaraDataChannelVariableBuffer`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDCGameDataVariableBuffer {
    pub var_name: String,
    pub var_type_size: usize,
    pub data: Vec<u8>,
    pub prev_data: Vec<u8>,
}

impl FNDCGameDataVariableBuffer {
    /// Construct an empty buffer for `var_name` with element size `var_type_size`.
    pub fn new(var_name: impl Into<String>, var_type_size: usize) -> Self {
        Self {
            var_name: var_name.into(),
            var_type_size,
            data: Vec::new(),
            prev_data: Vec::new(),
        }
    }

    /// Clear current and previous buffers and release capacity matching `Empty`.
    pub fn empty(&mut self) {
        self.data.clear();
        self.prev_data.clear();
    }

    /// Zero-length reset retaining capacity matching `Reset`.
    pub fn reset(&mut self) {
        self.data.clear();
        self.prev_data.clear();
    }

    /// Advance frame by optionally moving `data` into `prev_data` matching `BeginFrame`.
    pub fn begin_frame(&mut self, b_keep_previous: bool) {
        if b_keep_previous {
            std::mem::swap(&mut self.prev_data, &mut self.data);
        } else {
            self.prev_data.clear();
        }
        self.data.clear();
    }

    /// Resize current storage to hold `count` elements matching `SetNum`.
    pub fn set_num(&mut self, count: usize) {
        self.data
            .resize(count.saturating_mul(self.var_type_size), 0);
    }

    /// Reserve storage for `count` elements matching `Reserve`.
    pub fn reserve(&mut self, count: usize) {
        let needed = count.saturating_mul(self.var_type_size);
        if needed > self.data.capacity() {
            self.data.reserve(needed - self.data.len());
        }
    }

    /// Write raw element bytes at `index` into current frame storage.
    pub fn write_element(&mut self, index: usize, bytes: &[u8]) -> bool {
        if bytes.len() != self.var_type_size {
            return false;
        }
        let start = index.saturating_mul(self.var_type_size);
        let end = start + self.var_type_size;
        if end > self.data.len() {
            return false;
        }
        self.data[start..end].copy_from_slice(bytes);
        true
    }

    /// Read raw element bytes at `index` from current or previous frame storage.
    pub fn read_element(&self, index: usize, b_previous_frame: bool) -> Option<&[u8]> {
        let buf = if b_previous_frame {
            &self.prev_data
        } else {
            &self.data
        };
        let start = index.saturating_mul(self.var_type_size);
        let end = start + self.var_type_size;
        buf.get(start..end)
    }
}

/// Game-thread Niagara Data Channel payload with LWC dataset marshaling matching `FNiagaraDataChannelGameData`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataChannelGameDataBuffer {
    pub variables: Vec<FNDCGameDataVarDesc>,
    pub variable_indices: HashMap<String, usize>,
    pub variable_data: Vec<FNDCGameDataVariableBuffer>,
    pub num_elements: usize,
    pub prev_num_elements: usize,
    pub max_elements: usize,
    pub b_keep_previous_frame_data: bool,
}

impl FNiagaraDataChannelGameDataBuffer {
    /// Initialize variable buffers from `variables` matching `FNiagaraDataChannelGameData::Init`.
    pub fn init(&mut self, variables: Vec<FNDCGameDataVarDesc>, b_keep_previous_frame_data: bool) {
        self.variables = variables;
        self.b_keep_previous_frame_data = b_keep_previous_frame_data;
        self.variable_indices.clear();
        self.variable_data.clear();
        self.num_elements = 0;
        self.prev_num_elements = 0;
        self.max_elements = 0;
        for (idx, desc) in self.variables.iter().enumerate() {
            self.variable_indices.insert(desc.name.clone(), idx);
            self.variable_data.push(FNDCGameDataVariableBuffer::new(
                desc.name.clone(),
                desc.var_type.game_byte_size(),
            ));
        }
    }

    /// Clear all element data matching `Empty`.
    pub fn empty(&mut self) {
        self.num_elements = 0;
        self.prev_num_elements = 0;
        self.max_elements = 0;
        for buf in &mut self.variable_data {
            buf.empty();
        }
    }

    /// Reset current and previous counts matching `Reset`.
    pub fn reset(&mut self) {
        self.num_elements = 0;
        self.prev_num_elements = 0;
        for buf in &mut self.variable_data {
            buf.reset();
        }
    }

    /// Advance frame, preserving previous frame data when configured matching `BeginFrame`.
    pub fn begin_frame(&mut self) {
        self.prev_num_elements = if self.b_keep_previous_frame_data {
            self.num_elements
        } else {
            0
        };
        self.num_elements = 0;
        for buf in &mut self.variable_data {
            buf.begin_frame(self.b_keep_previous_frame_data);
        }
    }

    /// Resize all variable buffers to `new_num` elements matching `SetNum`.
    pub fn set_num(&mut self, new_num: usize) {
        self.num_elements = new_num;
        self.max_elements = self.max_elements.max(new_num);
        for buf in &mut self.variable_data {
            buf.set_num(new_num);
        }
    }

    /// Reserve element capacity across all variable buffers matching `Reserve`.
    pub fn reserve(&mut self, new_num: usize) {
        self.max_elements = self.max_elements.max(new_num);
        for buf in &mut self.variable_data {
            buf.reserve(new_num);
        }
    }

    /// Return current frame element count matching `Num`.
    pub fn num(&self) -> usize {
        self.num_elements
    }

    /// Return previous frame element count matching `PrevNum`.
    pub fn prev_num(&self) -> usize {
        self.prev_num_elements
    }

    /// Locate variable buffer by `(name, var_type)` allowing enum-as-int32 matching `FindVariableBuffer`.
    pub fn find_variable_buffer(
        &self,
        name: &str,
        expected_type: ENDCGameDataVarType,
    ) -> Option<&FNDCGameDataVariableBuffer> {
        let &idx = self.variable_indices.get(name)?;
        let desc = self.variables.get(idx)?;
        if desc.var_type == expected_type
            || (desc.var_type == ENDCGameDataVarType::Enum
                && expected_type == ENDCGameDataVarType::Int32)
        {
            self.variable_data.get(idx)
        } else {
            None
        }
    }

    /// Mutably locate variable buffer by `(name, var_type)` allowing enum-as-int32 matching `FindVariableBuffer`.
    pub fn find_variable_buffer_mut(
        &mut self,
        name: &str,
        expected_type: ENDCGameDataVarType,
    ) -> Option<&mut FNDCGameDataVariableBuffer> {
        let &idx = self.variable_indices.get(name)?;
        let desc = self.variables.get(idx)?;
        if desc.var_type == expected_type
            || (desc.var_type == ENDCGameDataVarType::Enum
                && expected_type == ENDCGameDataVarType::Int32)
        {
            self.variable_data.get_mut(idx)
        } else {
            None
        }
    }

    /// Append another compatible `FNiagaraDataChannelGameDataBuffer` matching `AppendFromGameData`.
    pub fn append_from_game_data(&mut self, other: &Self) -> bool {
        if self.variables != other.variables {
            return false;
        }
        self.num_elements += other.num_elements;
        for (dst, src) in self.variable_data.iter_mut().zip(&other.variable_data) {
            dst.data.extend_from_slice(&src.data);
        }
        true
    }

    /// Replace one variable's raw buffer from SimCache bytes when element size matches `SetFromSimCache`.
    pub fn set_from_sim_cache(&mut self, var_name: &str, data: &[u8], element_size: usize) -> bool {
        if let Some(&idx) = self.variable_indices.get(var_name)
            && let Some(buf) = self.variable_data.get_mut(idx)
            && buf.var_type_size == element_size
        {
            buf.data.clear();
            buf.data.extend_from_slice(data);
            return true;
        }
        false
    }

    /// Write game-thread LWC values into a simulation `FNiagaraDataBuffer` matching `WriteToDataSet`.
    pub fn write_to_data_set(
        &self,
        compiled: &FNiagaraDataSetCompiledData,
        dest_buffer: &mut FNiagaraDataBuffer,
        dest_start_idx: usize,
        simulation_lwc_tile_origin: [f64; 3],
    ) {
        if self.num_elements == 0 {
            return;
        }
        let converter = FNiagaraLWCConverter::new(simulation_lwc_tile_origin);
        dest_buffer.set_num_instances((dest_start_idx + self.num_elements) as u32);

        for (var_idx, desc) in self.variables.iter().enumerate() {
            let Some(sim_idx) = compiled.variables.iter().position(|v| v.name == desc.name) else {
                continue;
            };
            let Some(layout) = compiled.variable_layouts.get(sim_idx) else {
                continue;
            };
            let buf = &self.variable_data[var_idx];
            let f_start = layout.get_float_component_start() as usize;
            let i_start = layout.get_int32_component_start() as usize;
            let h_start = layout.get_half_component_start() as usize;

            for i in 0..self.num_elements {
                let Some(bytes) = buf.read_element(i, false) else {
                    continue;
                };
                let dst_i = dest_start_idx + i;
                match desc.var_type {
                    ENDCGameDataVarType::Double => {
                        if let Some(v) = read_f64(bytes, 0) {
                            set_buf_float(dest_buffer, f_start, dst_i, v as f32);
                        }
                    }
                    ENDCGameDataVarType::Float => {
                        if let Some(v) = read_f32(bytes, 0) {
                            set_buf_float(dest_buffer, f_start, dst_i, v);
                        }
                    }
                    ENDCGameDataVarType::Vec2D => {
                        for c in 0..2 {
                            if let Some(v) = read_f64(bytes, c * 8) {
                                set_buf_float(dest_buffer, f_start + c, dst_i, v as f32);
                            }
                        }
                    }
                    ENDCGameDataVarType::Vec3D => {
                        for c in 0..3 {
                            if let Some(v) = read_f64(bytes, c * 8) {
                                set_buf_float(dest_buffer, f_start + c, dst_i, v as f32);
                            }
                        }
                    }
                    ENDCGameDataVarType::Position => {
                        if let (Some(x), Some(y), Some(z)) =
                            (read_f64(bytes, 0), read_f64(bytes, 8), read_f64(bytes, 16))
                        {
                            let sim = converter.convert_world_to_simulation_position([x, y, z]);
                            set_buf_float(dest_buffer, f_start, dst_i, sim[0]);
                            set_buf_float(dest_buffer, f_start + 1, dst_i, sim[1]);
                            set_buf_float(dest_buffer, f_start + 2, dst_i, sim[2]);
                        }
                    }
                    ENDCGameDataVarType::Vec4D | ENDCGameDataVarType::QuatD => {
                        for c in 0..4 {
                            if let Some(v) = read_f64(bytes, c * 8) {
                                set_buf_float(dest_buffer, f_start + c, dst_i, v as f32);
                            }
                        }
                    }
                    ENDCGameDataVarType::Color => {
                        for c in 0..4 {
                            if let Some(v) = read_f32(bytes, c * 4) {
                                set_buf_float(dest_buffer, f_start + c, dst_i, v);
                            }
                        }
                    }
                    ENDCGameDataVarType::Int32
                    | ENDCGameDataVarType::Enum
                    | ENDCGameDataVarType::Bool => {
                        if let Some(v) = read_i32(bytes, 0) {
                            set_buf_int32(dest_buffer, i_start, dst_i, v);
                        }
                    }
                    ENDCGameDataVarType::Half => {
                        if let Some(v) = read_u16(bytes, 0) {
                            set_buf_half(dest_buffer, h_start, dst_i, v);
                        }
                    }
                    ENDCGameDataVarType::NiagaraID => {
                        if let (Some(a), Some(b)) = (read_i32(bytes, 0), read_i32(bytes, 4)) {
                            set_buf_int32(dest_buffer, i_start, dst_i, a);
                            set_buf_int32(dest_buffer, i_start + 1, dst_i, b);
                        }
                    }
                    ENDCGameDataVarType::SpawnInfo => {
                        if let (Some(c), Some(t), Some(dt), Some(g)) = (
                            read_i32(bytes, 0),
                            read_f32(bytes, 4),
                            read_f32(bytes, 8),
                            read_i32(bytes, 12),
                        ) {
                            set_buf_int32(dest_buffer, i_start, dst_i, c);
                            set_buf_float(dest_buffer, f_start, dst_i, t);
                            set_buf_float(dest_buffer, f_start + 1, dst_i, dt);
                            set_buf_int32(dest_buffer, i_start + 1, dst_i, g);
                        }
                    }
                }
            }
        }
    }

    /// Append simulation dataset elements back into game-thread LWC buffers matching `AppendFromDataSet`.
    pub fn append_from_data_set(
        &mut self,
        compiled: &FNiagaraDataSetCompiledData,
        src_buffer: &FNiagaraDataBuffer,
        simulation_lwc_tile_origin: [f64; 3],
    ) {
        let num_instances = src_buffer.get_num_instances() as usize;
        if num_instances == 0 {
            return;
        }
        let start_idx = self.num_elements;
        let new_total = start_idx + num_instances;
        self.set_num(new_total);
        let converter = FNiagaraLWCConverter::new(simulation_lwc_tile_origin);

        for var_idx in 0..self.variables.len() {
            let desc = self.variables[var_idx].clone();
            let Some(sim_idx) = compiled.variables.iter().position(|v| v.name == desc.name) else {
                continue;
            };
            let Some(layout) = compiled.variable_layouts.get(sim_idx) else {
                continue;
            };
            let f_start = layout.get_float_component_start() as usize;
            let i_start = layout.get_int32_component_start() as usize;
            let h_start = layout.get_half_component_start() as usize;
            let buf = &mut self.variable_data[var_idx];

            for i in 0..num_instances {
                let dst_i = start_idx + i;
                match desc.var_type {
                    ENDCGameDataVarType::Double => {
                        let v = f64::from(get_buf_float(src_buffer, f_start, i));
                        buf.write_element(dst_i, &v.to_le_bytes());
                    }
                    ENDCGameDataVarType::Float => {
                        let v = get_buf_float(src_buffer, f_start, i);
                        buf.write_element(dst_i, &v.to_le_bytes());
                    }
                    ENDCGameDataVarType::Position => {
                        let sim = [
                            get_buf_float(src_buffer, f_start, i),
                            get_buf_float(src_buffer, f_start + 1, i),
                            get_buf_float(src_buffer, f_start + 2, i),
                        ];
                        let world = converter.convert_simulation_position_to_world(sim);
                        let mut raw = [0u8; 24];
                        raw[0..8].copy_from_slice(&world[0].to_le_bytes());
                        raw[8..16].copy_from_slice(&world[1].to_le_bytes());
                        raw[16..24].copy_from_slice(&world[2].to_le_bytes());
                        buf.write_element(dst_i, &raw);
                    }
                    ENDCGameDataVarType::Vec3D => {
                        let mut raw = [0u8; 24];
                        for c in 0..3 {
                            let v = f64::from(get_buf_float(src_buffer, f_start + c, i));
                            raw[c * 8..c * 8 + 8].copy_from_slice(&v.to_le_bytes());
                        }
                        buf.write_element(dst_i, &raw);
                    }
                    ENDCGameDataVarType::Int32
                    | ENDCGameDataVarType::Enum
                    | ENDCGameDataVarType::Bool => {
                        let v = get_buf_int32(src_buffer, i_start, i);
                        buf.write_element(dst_i, &v.to_le_bytes());
                    }
                    ENDCGameDataVarType::Half => {
                        let v = get_buf_half(src_buffer, h_start, i);
                        buf.write_element(dst_i, &v.to_le_bytes());
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Write a float into a `FNiagaraDataBuffer` component slot.
fn set_buf_float(buf: &mut FNiagaraDataBuffer, comp: usize, inst: usize, val: f32) {
    if let Some(c) = buf.get_float_component_mut(comp)
        && let Some(slot) = c.get_mut(inst)
    {
        *slot = val.to_bits();
    }
}

/// Write an int32 into a `FNiagaraDataBuffer` component slot.
fn set_buf_int32(buf: &mut FNiagaraDataBuffer, comp: usize, inst: usize, val: i32) {
    if let Some(c) = buf.get_int32_component_mut(comp)
        && let Some(slot) = c.get_mut(inst)
    {
        *slot = val as u32;
    }
}

/// Write a half float into a `FNiagaraDataBuffer` component slot.
fn set_buf_half(buf: &mut FNiagaraDataBuffer, comp: usize, inst: usize, val: u16) {
    if let Some(c) = buf.get_half_component_mut(comp)
        && let Some(slot) = c.get_mut(inst)
    {
        *slot = u32::from(val);
    }
}

/// Read a float from a `FNiagaraDataBuffer` component slot.
fn get_buf_float(buf: &FNiagaraDataBuffer, comp: usize, inst: usize) -> f32 {
    buf.get_float_component(comp)
        .and_then(|c| c.get(inst))
        .map(|&w| f32::from_bits(w))
        .unwrap_or(0.0)
}

/// Read an int32 from a `FNiagaraDataBuffer` component slot.
fn get_buf_int32(buf: &FNiagaraDataBuffer, comp: usize, inst: usize) -> i32 {
    buf.get_int32_component(comp)
        .and_then(|c| c.get(inst))
        .map(|&w| w as i32)
        .unwrap_or(0)
}

/// Read a half float from a `FNiagaraDataBuffer` component slot.
fn get_buf_half(buf: &FNiagaraDataBuffer, comp: usize, inst: usize) -> u16 {
    buf.get_half_component(comp)
        .and_then(|c| c.get(inst))
        .map(|&w| w as u16)
        .unwrap_or(0)
}

/// Decode a little-endian `f64` from `bytes` at `offset`.
fn read_f64(bytes: &[u8], offset: usize) -> Option<f64> {
    let arr: [u8; 8] = bytes.get(offset..offset + 8)?.try_into().ok()?;
    Some(f64::from_le_bytes(arr))
}

/// Decode a little-endian `f32` from `bytes` at `offset`.
fn read_f32(bytes: &[u8], offset: usize) -> Option<f32> {
    let arr: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(f32::from_le_bytes(arr))
}

/// Decode a little-endian `i32` from `bytes` at `offset`.
fn read_i32(bytes: &[u8], offset: usize) -> Option<i32> {
    let arr: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(i32::from_le_bytes(arr))
}

/// Decode a little-endian `u16` from `bytes` at `offset`.
fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let arr: [u8; 2] = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(arr))
}
