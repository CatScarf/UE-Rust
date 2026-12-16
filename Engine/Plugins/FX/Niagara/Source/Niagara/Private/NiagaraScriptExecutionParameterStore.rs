use std::sync::Arc;

/// HLSL uniform buffer alignment in bytes matching UE `SHADER_PARAMETER_STRUCT_ALIGNMENT`.
pub const SHADER_PARAMETER_STRUCT_ALIGNMENT: u32 = 16;

/// Prefix prepended to previous-frame parameters for interpolated spawn scripts.
pub const INTERPOLATED_PARAMETER_PREFIX: &str = "PREV_";

/// Padding copy entry between compact CPU parameter storage and GPU uniform buffers matching `FNiagaraScriptExecutionPaddingInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptExecutionPaddingInfo {
    pub src_offset: u16,
    pub dest_offset: u16,
    pub src_size: u16,
    pub dest_size: u16,
}

impl FNiagaraScriptExecutionPaddingInfo {
    /// Construct a validated padding info descriptor.
    pub fn new(src_offset: u32, dest_offset: u32, src_size: u32, dest_size: u32) -> Self {
        Self {
            src_offset: src_offset as u16,
            dest_offset: dest_offset as u16,
            src_size: src_size as u16,
            dest_size: dest_size as u16,
        }
    }
}

/// Supported parameter primitive or struct layout kinds for `GenerateLayoutInfoInternal`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EExecutionParamType {
    Bool,
    Int32,
    Float,
    Vec2,
    Vec3,
    Position,
    Vec4,
    Color,
    Quat,
    Matrix4,
    Half,
    HalfVec2,
    HalfVec3,
    HalfVec4,
    Struct(Vec<EExecutionParamType>),
}

impl EExecutionParamType {
    /// Return the compact CPU byte size of this type.
    pub fn cpu_byte_size(&self) -> usize {
        match self {
            Self::Bool | Self::Int32 | Self::Float => 4,
            Self::Vec2 => 8,
            Self::Vec3 | Self::Position => 12,
            Self::Vec4 | Self::Color | Self::Quat => 16,
            Self::Matrix4 => 64,
            Self::Half => 2,
            Self::HalfVec2 => 4,
            Self::HalfVec3 => 6,
            Self::HalfVec4 => 8,
            Self::Struct(fields) => fields.iter().map(Self::cpu_byte_size).sum(),
        }
    }
}

/// Align `offset` up to `alignment` (power of two).
pub fn align_up(offset: u32, alignment: u32) -> u32 {
    if alignment <= 1 {
        return offset;
    }
    let mask = alignment - 1;
    (offset + mask) & !mask
}

/// Align `src_offset` to 16 bytes only when `size` does not fit in the remaining 16-byte lane matching `OffsetAlign`.
pub fn offset_align(src_offset: u32, size: u32) -> u32 {
    let remaining =
        SHADER_PARAMETER_STRUCT_ALIGNMENT - (src_offset % SHADER_PARAMETER_STRUCT_ALIGNMENT);
    if size <= remaining {
        src_offset
    } else {
        align_up(src_offset, SHADER_PARAMETER_STRUCT_ALIGNMENT)
    }
}

/// Parameter entry stored inside an execution parameter store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FExecutionParameterEntry {
    pub name: String,
    pub param_type: EExecutionParamType,
    pub offset: usize,
    pub size: usize,
}

/// Compiled execution-ready parameter store matching UE `FNiagaraScriptExecutionParameterStore`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScriptExecutionParameterStore {
    pub debug_name: String,
    pub parameters: Vec<FExecutionParameterEntry>,
    pub parameter_data: Vec<u8>,
    pub data_interfaces: Vec<u64>,
    pub uobjects: Vec<u64>,
    pub cached_script_literals: Vec<u8>,
    pub padding_info: Vec<FNiagaraScriptExecutionPaddingInfo>,
    pub padded_parameter_size: u32,
    pub parameter_size: usize,
    pub b_initialized: bool,
}

impl FNiagaraScriptExecutionParameterStore {
    /// Generate HLSL 16-byte padded uniform buffer layout entries matching `GenerateLayoutInfoInternal`.
    pub fn generate_layout_info_internal(
        members: &mut Vec<FNiagaraScriptExecutionPaddingInfo>,
        next_member_offset: &mut u32,
        param_type: &EExecutionParamType,
        mut src_offset: u32,
    ) -> u32 {
        const VECTOR_PADDED_SIZE: u32 = 16;
        match param_type {
            EExecutionParamType::Bool | EExecutionParamType::Int32 | EExecutionParamType::Float => {
                let dest = align_up(*next_member_offset, 4);
                members.push(FNiagaraScriptExecutionPaddingInfo::new(
                    src_offset, dest, 4, 4,
                ));
                src_offset += 4;
                *next_member_offset = dest + 4;
            }
            EExecutionParamType::Vec2 => {
                let dest = offset_align(*next_member_offset, VECTOR_PADDED_SIZE);
                members.push(FNiagaraScriptExecutionPaddingInfo::new(
                    src_offset,
                    dest,
                    8,
                    VECTOR_PADDED_SIZE,
                ));
                src_offset += 8;
                *next_member_offset = dest + VECTOR_PADDED_SIZE;
            }
            EExecutionParamType::Vec3 | EExecutionParamType::Position => {
                let dest = offset_align(*next_member_offset, VECTOR_PADDED_SIZE);
                members.push(FNiagaraScriptExecutionPaddingInfo::new(
                    src_offset,
                    dest,
                    12,
                    VECTOR_PADDED_SIZE,
                ));
                src_offset += 12;
                *next_member_offset = dest + VECTOR_PADDED_SIZE;
            }
            EExecutionParamType::Vec4 | EExecutionParamType::Color | EExecutionParamType::Quat => {
                let dest = align_up(*next_member_offset, 16);
                members.push(FNiagaraScriptExecutionPaddingInfo::new(
                    src_offset, dest, 16, 16,
                ));
                src_offset += 16;
                *next_member_offset = dest + 16;
            }
            EExecutionParamType::Matrix4 => {
                let dest = align_up(*next_member_offset, 16);
                members.push(FNiagaraScriptExecutionPaddingInfo::new(
                    src_offset, dest, 64, 64,
                ));
                src_offset += 64;
                *next_member_offset = dest + 64;
            }
            EExecutionParamType::Half => {
                let dest = align_up(*next_member_offset, 2);
                members.push(FNiagaraScriptExecutionPaddingInfo::new(
                    src_offset, dest, 2, 2,
                ));
                src_offset += 2;
                *next_member_offset = dest + 2;
            }
            EExecutionParamType::HalfVec2 => {
                let dest = offset_align(*next_member_offset, VECTOR_PADDED_SIZE);
                members.push(FNiagaraScriptExecutionPaddingInfo::new(
                    src_offset,
                    dest,
                    4,
                    VECTOR_PADDED_SIZE,
                ));
                src_offset += 4;
                *next_member_offset = dest + VECTOR_PADDED_SIZE;
            }
            EExecutionParamType::HalfVec3 => {
                let dest = offset_align(*next_member_offset, VECTOR_PADDED_SIZE);
                members.push(FNiagaraScriptExecutionPaddingInfo::new(
                    src_offset,
                    dest,
                    6,
                    VECTOR_PADDED_SIZE,
                ));
                src_offset += 6;
                *next_member_offset = dest + VECTOR_PADDED_SIZE;
            }
            EExecutionParamType::HalfVec4 => {
                let dest = offset_align(*next_member_offset, VECTOR_PADDED_SIZE);
                members.push(FNiagaraScriptExecutionPaddingInfo::new(
                    src_offset,
                    dest,
                    8,
                    VECTOR_PADDED_SIZE,
                ));
                src_offset += 8;
                *next_member_offset = dest + VECTOR_PADDED_SIZE;
            }
            EExecutionParamType::Struct(fields) => {
                *next_member_offset =
                    align_up(*next_member_offset, SHADER_PARAMETER_STRUCT_ALIGNMENT);
                for field in fields {
                    src_offset = Self::generate_layout_info_internal(
                        members,
                        next_member_offset,
                        field,
                        src_offset,
                    );
                }
            }
        }
        src_offset
    }

    /// Add one parameter with initial default bytes, returning its byte offset matching `AddParameter`.
    pub fn add_parameter(
        &mut self,
        name: impl Into<String>,
        param_type: EExecutionParamType,
        default_bytes: Option<&[u8]>,
    ) -> usize {
        let name_str = name.into();
        if let Some(existing) = self.parameters.iter().find(|p| p.name == name_str) {
            return existing.offset;
        }
        let size = param_type.cpu_byte_size();
        let offset = self.parameter_data.len();
        self.parameter_data.resize(offset + size, 0);
        if let Some(bytes) = default_bytes {
            let copy_len = size.min(bytes.len());
            self.parameter_data[offset..offset + copy_len].copy_from_slice(&bytes[..copy_len]);
        }
        self.parameters.push(FExecutionParameterEntry {
            name: name_str,
            param_type,
            offset,
            size,
        });
        offset
    }

    /// Initialize parameters, optional interpolated `PREV_` copies, literals, DIs, and GPU padding matching `InitFromOwningScript`.
    #[allow(clippy::too_many_arguments)]
    pub fn init_from_owning_script(
        &mut self,
        script_name: &str,
        params: &[(String, EExecutionParamType, Vec<u8>)],
        b_is_interpolated_spawn: bool,
        b_is_gpu_sim: bool,
        literals: &[u8],
        resolved_dis: &[u64],
        resolved_uobjects: &[u64],
    ) {
        self.empty();
        self.debug_name = format!("ScriptExecParamStore {script_name}");
        for (name, ty, bytes) in params {
            self.add_parameter(name.clone(), ty.clone(), Some(bytes));
        }
        self.parameter_size = self.parameter_data.len();

        if b_is_interpolated_spawn {
            for (name, ty, bytes) in params {
                let prev_name = format!("{INTERPOLATED_PARAMETER_PREFIX}{name}");
                self.add_parameter(prev_name, ty.clone(), Some(bytes));
            }
        }

        if !b_is_gpu_sim {
            self.cached_script_literals = literals.to_vec();
        }
        self.data_interfaces = resolved_dis.to_vec();
        self.uobjects = resolved_uobjects.to_vec();

        // Build GPU uniform buffer padding table for the primary parameter block.
        let mut next_dest = 0u32;
        for entry in &self.parameters {
            if entry.offset >= self.parameter_size {
                break;
            }
            Self::generate_layout_info_internal(
                &mut self.padding_info,
                &mut next_dest,
                &entry.param_type,
                entry.offset as u32,
            );
        }
        self.padded_parameter_size = align_up(next_dest, SHADER_PARAMETER_STRUCT_ALIGNMENT);
        self.b_initialized = true;
    }

    /// Pack compact CPU `parameter_data` into a 16-byte-aligned GPU constant buffer using `padding_info`.
    pub fn copy_to_padded_buffer(&self, src_data: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; self.padded_parameter_size as usize];
        for pad in &self.padding_info {
            let s0 = usize::from(pad.src_offset);
            let s1 = s0 + usize::from(pad.src_size);
            let d0 = usize::from(pad.dest_offset);
            let d1 = d0 + usize::from(pad.src_size);
            if s1 <= src_data.len() && d1 <= out.len() {
                out[d0..d1].copy_from_slice(&src_data[s0..s1]);
            }
        }
        out
    }

    /// Clear all stored parameters and reset initialization state matching `Empty`.
    pub fn empty(&mut self) {
        self.parameters.clear();
        self.parameter_data.clear();
        self.data_interfaces.clear();
        self.uobjects.clear();
        self.cached_script_literals.clear();
        self.padding_info.clear();
        self.padded_parameter_size = 0;
        self.parameter_size = 0;
        self.b_initialized = false;
    }
}

/// Per-instance runtime parameter store referencing a shared compiled layout matching `FNiagaraScriptInstanceParameterStore`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraScriptInstanceParameterStore {
    pub debug_name: String,
    pub parameter_data: Vec<u8>,
    pub data_interfaces: Vec<u64>,
    pub uobjects: Vec<u64>,
    script_parameter_store: Option<Arc<FNiagaraScriptExecutionParameterStore>>,
    pub b_initialized: bool,
}

impl FNiagaraScriptInstanceParameterStore {
    /// Initialize this instance store from a compiled `FNiagaraScriptExecutionParameterStore` matching `InitFromOwningContext`.
    pub fn init_from_owning_context(
        &mut self,
        script_name: &str,
        src_store: Option<Arc<FNiagaraScriptExecutionParameterStore>>,
    ) {
        self.debug_name = format!("ScriptExecParamStore {script_name}");
        if let Some(src) = src_store {
            self.parameter_data = src.parameter_data.clone();
            self.data_interfaces = src.data_interfaces.clone();
            self.uobjects = src.uobjects.clone();
            self.script_parameter_store = Some(src);
        } else {
            self.empty();
        }
        self.b_initialized = true;
    }

    /// Copy current-frame external parameters into the previous-frame interpolated block matching `CopyCurrToPrev`.
    pub fn copy_curr_to_prev(&mut self) -> bool {
        let Some(src) = &self.script_parameter_store else {
            return false;
        };
        let param_size = src.parameter_size;
        if param_size == 0 || self.parameter_data.len() < param_size * 2 {
            return false;
        }
        self.parameter_data.copy_within(0..param_size, param_size);
        true
    }

    /// Return byte size of external (non-previous) parameters matching `GetExternalParameterSize`.
    pub fn get_external_parameter_size(&self) -> u32 {
        self.script_parameter_store
            .as_ref()
            .map(|s| s.parameter_size as u32)
            .unwrap_or(0)
    }

    /// Return cached script literals matching `GetScriptLiterals`.
    pub fn get_script_literals(&self) -> &[u8] {
        self.script_parameter_store
            .as_ref()
            .map(|s| s.cached_script_literals.as_slice())
            .unwrap_or(&[])
    }

    /// Read parameter layout descriptors matching `ReadParameterVariables`.
    pub fn read_parameter_variables(&self) -> &[FExecutionParameterEntry] {
        self.script_parameter_store
            .as_ref()
            .map(|s| s.parameters.as_slice())
            .unwrap_or(&[])
    }

    /// Clear instance data and release shared layout reference matching `Empty`.
    pub fn empty(&mut self) {
        self.parameter_data.clear();
        self.data_interfaces.clear();
        self.uobjects.clear();
        self.script_parameter_store = None;
        self.b_initialized = false;
    }
}
