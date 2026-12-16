use crate::niagara_data_channel_game_data::{
    ENDCGameDataVarType, FNiagaraDataChannelGameDataBuffer,
};
use std::sync::atomic::{AtomicI32, Ordering};

static MISSING_NDC_ACCESSOR_MODE: AtomicI32 = AtomicI32::new(1);

/// Game-thread Niagara Data Channel reader matching UE `UNiagaraDataChannelReader`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataChannelReader {
    pub b_reading_previous_frame: bool,
    pub bound_data: Option<FNiagaraDataChannelGameDataBuffer>,
}

impl UNiagaraDataChannelReader {
    /// Release bound channel data matching `Cleanup`.
    pub fn cleanup(&mut self) {
        self.bound_data = None;
    }

    /// Bind a game-data snapshot for reading matching `InitAccess` / `BeginRead`.
    pub fn begin_read(
        &mut self,
        data: FNiagaraDataChannelGameDataBuffer,
        b_read_previous_frame: bool,
    ) -> bool {
        self.b_reading_previous_frame = b_read_previous_frame;
        self.bound_data = Some(data);
        true
    }

    /// Return the readable element count for the active frame matching `Num`.
    pub fn num(&self) -> usize {
        self.bound_data
            .as_ref()
            .map(|d| {
                if self.b_reading_previous_frame {
                    d.prev_num()
                } else {
                    d.num()
                }
            })
            .unwrap_or(0)
    }

    /// Read a double-precision float value matching `ReadFloat`.
    pub fn read_float(&self, var_name: &str, index: usize) -> (f64, bool) {
        if let Some(bytes) = self.read_raw(var_name, ENDCGameDataVarType::Double, index)
            && let Ok(arr) = <[u8; 8]>::try_from(bytes)
        {
            return (f64::from_le_bytes(arr), true);
        }
        (0.0, false)
    }

    /// Read a 2D double vector matching `ReadVector2D`.
    pub fn read_vector2d(&self, var_name: &str, index: usize) -> ([f64; 2], bool) {
        if let Some(bytes) = self.read_raw(var_name, ENDCGameDataVarType::Vec2D, index)
            && bytes.len() == 16
        {
            let x = f64::from_le_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]);
            let y = f64::from_le_bytes([
                bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14],
                bytes[15],
            ]);
            return ([x, y], true);
        }
        ([0.0; 2], false)
    }

    /// Read a 3D double vector matching `ReadVector`.
    pub fn read_vector(&self, var_name: &str, index: usize) -> ([f64; 3], bool) {
        self.read_vec3_typed(var_name, ENDCGameDataVarType::Vec3D, index)
    }

    /// Read a 3D LWC world position matching `ReadPosition`.
    pub fn read_position(&self, var_name: &str, index: usize) -> ([f64; 3], bool) {
        self.read_vec3_typed(var_name, ENDCGameDataVarType::Position, index)
    }

    /// Read a 4D linear color matching `ReadLinearColor`.
    pub fn read_linear_color(&self, var_name: &str, index: usize) -> ([f32; 4], bool) {
        if let Some(bytes) = self.read_raw(var_name, ENDCGameDataVarType::Color, index)
            && bytes.len() == 16
        {
            let r = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            let g = f32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
            let b = f32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
            let a = f32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
            return ([r, g, b, a], true);
        }
        ([1.0, 1.0, 1.0, 1.0], false)
    }

    /// Read a 32-bit integer (also accepting enum variables) matching `ReadInt`.
    pub fn read_int(&self, var_name: &str, index: usize) -> (i32, bool) {
        if let Some(bytes) = self.read_raw(var_name, ENDCGameDataVarType::Int32, index)
            && let Ok(arr) = <[u8; 4]>::try_from(bytes)
        {
            return (i32::from_le_bytes(arr), true);
        }
        (0, false)
    }

    /// Read an 8-bit enum value matching `ReadEnum`.
    pub fn read_enum(&self, var_name: &str, index: usize) -> (u8, bool) {
        let (v, ok) = self.read_int(var_name, index);
        (v as u8, ok)
    }

    /// Read a Niagara boolean (`-1` true / `0` false) matching `ReadBool`.
    pub fn read_bool(&self, var_name: &str, index: usize) -> (bool, bool) {
        if let Some(bytes) = self.read_raw(var_name, ENDCGameDataVarType::Bool, index)
            && let Ok(arr) = <[u8; 4]>::try_from(bytes)
        {
            return (i32::from_le_bytes(arr) != 0, true);
        }
        (false, false)
    }

    /// Read a `(index, acquire_tag)` Niagara ID pair matching `ReadID`.
    pub fn read_id(&self, var_name: &str, index: usize) -> ((i32, i32), bool) {
        if let Some(bytes) = self.read_raw(var_name, ENDCGameDataVarType::NiagaraID, index)
            && bytes.len() == 8
        {
            let a = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            let b = i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
            return ((a, b), true);
        }
        ((0, 0), false)
    }

    /// Internal typed 3D double vector reader.
    fn read_vec3_typed(
        &self,
        var_name: &str,
        var_type: ENDCGameDataVarType,
        index: usize,
    ) -> ([f64; 3], bool) {
        if let Some(bytes) = self.read_raw(var_name, var_type, index)
            && bytes.len() == 24
        {
            let x = f64::from_le_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]);
            let y = f64::from_le_bytes([
                bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14],
                bytes[15],
            ]);
            let z = f64::from_le_bytes([
                bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22],
                bytes[23],
            ]);
            return ([x, y, z], true);
        }
        ([0.0; 3], false)
    }

    /// Internal raw byte lookup into `bound_data`.
    fn read_raw(
        &self,
        var_name: &str,
        var_type: ENDCGameDataVarType,
        index: usize,
    ) -> Option<&[u8]> {
        self.bound_data
            .as_ref()?
            .find_variable_buffer(var_name, var_type)?
            .read_element(index, self.b_reading_previous_frame)
    }
}

/// Game-thread Niagara Data Channel writer matching UE `UNiagaraDataChannelWriter`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataChannelWriter {
    pub start_index: usize,
    pub count: usize,
    pub b_visible_to_game: bool,
    pub b_visible_to_cpu: bool,
    pub b_visible_to_gpu: bool,
    pub debug_source: String,
    pub data: Option<FNiagaraDataChannelGameDataBuffer>,
}

impl UNiagaraDataChannelWriter {
    /// Release active write buffer matching `Cleanup`.
    pub fn cleanup(&mut self) {
        self.data = None;
        self.start_index = 0;
        self.count = 0;
    }

    /// Reserve `count` new elements at the tail of `target` matching `InitWrite` / `BeginWrite`.
    pub fn begin_write(
        &mut self,
        mut target: FNiagaraDataChannelGameDataBuffer,
        count: usize,
        b_visible_to_game: bool,
        b_visible_to_cpu: bool,
        b_visible_to_gpu: bool,
        debug_source: impl Into<String>,
    ) -> bool {
        if count == 0 {
            return false;
        }
        self.start_index = target.num();
        target.set_num(self.start_index + count);
        self.count = count;
        self.b_visible_to_game = b_visible_to_game;
        self.b_visible_to_cpu = b_visible_to_cpu;
        self.b_visible_to_gpu = b_visible_to_gpu;
        self.debug_source = debug_source.into();
        self.data = Some(target);
        true
    }

    /// Return total element count in the active write buffer matching `Num`.
    pub fn num(&self) -> usize {
        self.data.as_ref().map(|d| d.num()).unwrap_or(0)
    }

    /// Write a double-precision float at `start_index + index` matching `WriteFloat`.
    pub fn write_float(&mut self, var_name: &str, index: usize, value: f64) -> bool {
        self.write_raw(
            var_name,
            ENDCGameDataVarType::Double,
            index,
            &value.to_le_bytes(),
        )
    }

    /// Write a 3D double vector at `start_index + index` matching `WriteVector`.
    pub fn write_vector(&mut self, var_name: &str, index: usize, value: [f64; 3]) -> bool {
        self.write_vec3_typed(var_name, ENDCGameDataVarType::Vec3D, index, value)
    }

    /// Write an LWC world position at `start_index + index` matching `WritePosition`.
    pub fn write_position(&mut self, var_name: &str, index: usize, value: [f64; 3]) -> bool {
        self.write_vec3_typed(var_name, ENDCGameDataVarType::Position, index, value)
    }

    /// Write a linear color at `start_index + index` matching `WriteLinearColor`.
    pub fn write_linear_color(&mut self, var_name: &str, index: usize, value: [f32; 4]) -> bool {
        let mut raw = [0u8; 16];
        for c in 0..4 {
            raw[c * 4..c * 4 + 4].copy_from_slice(&value[c].to_le_bytes());
        }
        self.write_raw(var_name, ENDCGameDataVarType::Color, index, &raw)
    }

    /// Write a 32-bit int (or enum) at `start_index + index` matching `WriteInt`.
    pub fn write_int(&mut self, var_name: &str, index: usize, value: i32) -> bool {
        self.write_raw(
            var_name,
            ENDCGameDataVarType::Int32,
            index,
            &value.to_le_bytes(),
        )
    }

    /// Write an 8-bit enum value matching `WriteEnum`.
    pub fn write_enum(&mut self, var_name: &str, index: usize, value: u8) -> bool {
        self.write_int(var_name, index, i32::from(value))
    }

    /// Write a Niagara boolean (`-1` true / `0` false) matching `WriteBool`.
    pub fn write_bool(&mut self, var_name: &str, index: usize, value: bool) -> bool {
        let encoded: i32 = if value { -1 } else { 0 };
        self.write_raw(
            var_name,
            ENDCGameDataVarType::Bool,
            index,
            &encoded.to_le_bytes(),
        )
    }

    /// Write a `(index, acquire_tag)` Niagara ID pair matching `WriteID`.
    pub fn write_id(&mut self, var_name: &str, index: usize, id: (i32, i32)) -> bool {
        let mut raw = [0u8; 8];
        raw[0..4].copy_from_slice(&id.0.to_le_bytes());
        raw[4..8].copy_from_slice(&id.1.to_le_bytes());
        self.write_raw(var_name, ENDCGameDataVarType::NiagaraID, index, &raw)
    }

    /// Finalize write and return the updated game-data buffer.
    pub fn take_data(&mut self) -> Option<FNiagaraDataChannelGameDataBuffer> {
        self.data.take()
    }

    /// Internal typed 3D vector writer.
    fn write_vec3_typed(
        &mut self,
        var_name: &str,
        var_type: ENDCGameDataVarType,
        index: usize,
        value: [f64; 3],
    ) -> bool {
        let mut raw = [0u8; 24];
        raw[0..8].copy_from_slice(&value[0].to_le_bytes());
        raw[8..16].copy_from_slice(&value[1].to_le_bytes());
        raw[16..24].copy_from_slice(&value[2].to_le_bytes());
        self.write_raw(var_name, var_type, index, &raw)
    }

    /// Internal raw byte write helper.
    fn write_raw(
        &mut self,
        var_name: &str,
        var_type: ENDCGameDataVarType,
        index: usize,
        bytes: &[u8],
    ) -> bool {
        let abs_idx = self.start_index + index;
        if let Some(target) = self.data.as_mut()
            && let Some(buf) = target.find_variable_buffer_mut(var_name, var_type)
        {
            return buf.write_element(abs_idx, bytes);
        }
        false
    }
}

/// Typed variable binding descriptor matching UE `FNDCVarAccessorBase`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNDCVarAccessorBase {
    pub variable_name: String,
    pub var_type: ENDCGameDataVarType,
    pub var_offset: Option<usize>,
    pub b_is_required: bool,
}

impl FNDCVarAccessorBase {
    /// Construct an unbound variable accessor descriptor.
    pub fn new(
        variable_name: impl Into<String>,
        var_type: ENDCGameDataVarType,
        b_is_required: bool,
    ) -> Self {
        Self {
            variable_name: variable_name.into(),
            var_type,
            var_offset: None,
            b_is_required,
        }
    }

    /// Resolve `var_offset` against `game_data` (allowing enum->int fallback) matching `FNDCVarAccessorBase::Init`.
    pub fn init(&mut self, game_data: &FNiagaraDataChannelGameDataBuffer) {
        self.var_offset = None;
        if let Some(&idx) = game_data.variable_indices.get(&self.variable_name) {
            let desc = &game_data.variables[idx];
            if desc.var_type == self.var_type
                || (self.var_type == ENDCGameDataVarType::Enum
                    && desc.var_type == ENDCGameDataVarType::Int32)
            {
                self.var_offset = Some(idx);
            }
        }
    }
}

/// User-code accessor collection validating required NDC variables matching `FNDCAccessorBase`.
#[derive(Clone, Debug, Default)]
pub struct FNDCAccessorBase {
    pub variable_accessors: Vec<FNDCVarAccessorBase>,
}

impl FNDCAccessorBase {
    /// Configure `fx.Niagara.DataChannels.MissingNDCAccessorMode` CVar.
    pub fn set_missing_accessor_mode(mode: i32) {
        MISSING_NDC_ACCESSOR_MODE.store(mode, Ordering::Release);
    }

    /// Bind all variable accessors against `game_data` and return missing required variable names matching `Init`.
    pub fn init(&mut self, game_data: &FNiagaraDataChannelGameDataBuffer) -> Vec<String> {
        let mode = MISSING_NDC_ACCESSOR_MODE.load(Ordering::Acquire);
        let mut missing = Vec::new();
        for acc in &mut self.variable_accessors {
            acc.init(game_data);
            if mode > 0 && acc.var_offset.is_none() && acc.b_is_required {
                missing.push(acc.variable_name.clone());
            }
        }
        missing
    }
}
