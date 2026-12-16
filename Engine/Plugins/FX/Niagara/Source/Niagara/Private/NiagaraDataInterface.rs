use crate::niagara_gpu_system_tick::FNiagaraComputeInstanceData;
use crate::simulation_stage_compile_data::ENiagaraGpuDispatchType;
use hashbrown::HashSet;

/// Invalid UE object name characters matching `INVALID_OBJECTNAME_CHARACTERS`.
const INVALID_OBJECTNAME_CHARS: &str = "\"' ,.&!~\n\r\t@#(){}[]=;^%$`";

/// Object flag bit for `RF_Public`.
pub const RF_PUBLIC_FLAG: u32 = 0x0000_0001;

/// Base render-thread proxy metadata matching `FNiagaraDataInterfaceProxy`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDataInterfaceProxyBase {
    pub source_di_name: String,
    pub source_di_name_rt: String,
}

impl FNiagaraDataInterfaceProxyBase {
    /// Update both GT and RT source DI names when changed matching `SetSourceDIName`.
    pub fn set_source_di_name(&mut self, name: impl Into<String>) -> bool {
        let new_name = name.into();
        if self.source_di_name == new_name {
            return false;
        }
        self.source_di_name = new_name.clone();
        self.source_di_name_rt = new_name;
        true
    }
}

/// Resolved DI entry consumed by `FNDIStageTickHandler::init`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNDIStageTickCandidate {
    pub data_interface_id: u64,
    pub instance_data_index: usize,
    pub has_pre_stage_tick: bool,
    pub has_post_stage_tick: bool,
}

/// Deduplicated CPU pre/post-stage tick dispatcher matching UE `FNDIStageTickHandler`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDIStageTickHandler {
    pub script_usage: String,
    pub pre_stage_tick_list: Vec<usize>,
    pub post_stage_tick_list: Vec<usize>,
}

impl FNDIStageTickHandler {
    /// Deduplicate resolved DIs and populate pre/post stage tick lists matching `Init`.
    pub fn init(&mut self, script_usage: impl Into<String>, candidates: &[FNDIStageTickCandidate]) {
        self.script_usage = script_usage.into();
        self.pre_stage_tick_list.clear();
        self.post_stage_tick_list.clear();
        let mut seen: HashSet<u64> = HashSet::new();
        for c in candidates {
            if c.data_interface_id != 0 && seen.insert(c.data_interface_id) {
                if c.has_pre_stage_tick {
                    self.pre_stage_tick_list.push(c.instance_data_index);
                }
                if c.has_post_stage_tick {
                    self.post_stage_tick_list.push(c.instance_data_index);
                }
            }
        }
    }

    /// Execute `callback` for every DI instance requiring a pre-stage tick matching `PreStageTick`.
    pub fn pre_stage_tick<F>(&self, mut callback: F)
    where
        F: FnMut(usize),
    {
        for &idx in &self.pre_stage_tick_list {
            callback(idx);
        }
    }

    /// Execute `callback` for every DI instance requiring a post-stage tick matching `PostStageTick`.
    pub fn post_stage_tick<F>(&self, mut callback: F)
    where
        F: FnMut(usize),
    {
        for &idx in &self.post_stage_tick_list {
            callback(idx);
        }
    }
}

/// Function signature used for DI validation matching `UNiagaraDataInterface::ValidateFunction`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraDIFunctionSig {
    pub name: String,
    pub input_types: Vec<String>,
    pub output_types: Vec<String>,
}

/// Validation result matching `UNiagaraDataInterface::ValidateFunction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENDIFunctionValidationResult {
    Valid,
    ParameterMismatch,
    UnknownFunction,
}

/// Shader parameter binding range used by `FNiagaraDataInterfaceSetShaderParametersContext`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FShaderParamBindingRange {
    pub byte_offset: u16,
    pub byte_size: u16,
}

/// Included parameter struct offset table entry matching `FNiagaraDataInterfaceStructIncludeInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraDIStructIncludeInfo {
    pub struct_name: String,
    pub parameter_offset: u16,
}

/// GPU shader parameter binding query context matching `FNiagaraDataInterfaceSetShaderParametersContext`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDISetShaderParametersContext {
    pub system_instance_id: u64,
    pub system_lwc_tile: [f32; 3],
    pub data_interface_proxy_id: u64,
    pub sim_stage_index: usize,
    pub resource_offsets: Vec<u16>,
    pub bindless_resource_offsets: Vec<u16>,
    pub parameter_ranges: Vec<FShaderParamBindingRange>,
    pub struct_includes: Vec<FNiagaraDIStructIncludeInfo>,
}

impl FNiagaraDISetShaderParametersContext {
    /// Return true when a resource at `byte_offset` is bound by the shader matching `IsResourceBound`.
    pub fn is_resource_bound(&self, byte_offset: u16) -> bool {
        self.bindless_resource_offsets.contains(&byte_offset)
            || self.resource_offsets.contains(&byte_offset)
    }

    /// Return true when a scalar/vector parameter at `byte_offset` falls within a bound range matching `IsParameterBound`.
    pub fn is_parameter_bound(&self, byte_offset: u16) -> bool {
        for p in &self.parameter_ranges {
            if p.byte_offset > byte_offset {
                return false;
            }
            if byte_offset - p.byte_offset < p.byte_size {
                return true;
            }
        }
        false
    }

    /// Return true when any resource or parameter falls inside `[byte_start, byte_start + struct_size)` matching `IsStructBoundInternal`.
    pub fn is_struct_bound(&self, byte_start: u16, struct_size: u16) -> bool {
        let byte_end = byte_start.saturating_add(struct_size);
        for &off in &self.bindless_resource_offsets {
            if off >= byte_end {
                break;
            }
            if off >= byte_start {
                return true;
            }
        }
        for &off in &self.resource_offsets {
            if off >= byte_end {
                break;
            }
            if off >= byte_start {
                return true;
            }
        }
        for p in &self.parameter_ranges {
            if p.byte_offset >= byte_end {
                break;
            }
            if p.byte_offset >= byte_start {
                return true;
            }
        }
        false
    }

    /// Look up byte offset of an included parameter struct matching `GetParameterIncludedStructInternal`.
    pub fn get_parameter_included_struct(&self, struct_name: &str) -> Option<u16> {
        self.struct_includes
            .iter()
            .find(|s| s.struct_name == struct_name)
            .map(|s| s.parameter_offset)
    }

    /// Return true when this DI proxy is an output of the current simulation stage matching `IsOutputStage`.
    pub fn is_output_stage(&self, compute_instance: &FNiagaraComputeInstanceData) -> bool {
        compute_instance.is_output_stage(self.data_interface_proxy_id, self.sim_stage_index)
    }

    /// Return true when this DI proxy is the iteration interface of the current stage matching `IsIterationStage`.
    pub fn is_iteration_stage(&self, compute_instance: &FNiagaraComputeInstanceData) -> bool {
        compute_instance.is_iteration_stage(self.data_interface_proxy_id, self.sim_stage_index)
    }
}

/// Base metadata and helpers shared by all Niagara Data Interfaces matching `UNiagaraDataInterface`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceBase {
    pub class_name: String,
    pub b_render_data_dirty: bool,
    pub b_used_with_cpu_script: bool,
    pub b_used_with_gpu_script: bool,
    pub gpu_dispatch_type: ENiagaraGpuDispatchType,
    pub gpu_dispatch_num_threads: [i32; 3],
    pub gpu_use_indirect_dispatch: bool,
}

impl Default for UNiagaraDataInterfaceBase {
    /// Construct base DI state with clean flags and 1D 64-thread default dispatch.
    fn default() -> Self {
        Self {
            class_name: "NiagaraDataInterface".to_string(),
            b_render_data_dirty: false,
            b_used_with_cpu_script: false,
            b_used_with_gpu_script: false,
            gpu_dispatch_type: ENiagaraGpuDispatchType::OneD,
            gpu_dispatch_num_threads: [64, 1, 1],
            gpu_use_indirect_dispatch: false,
        }
    }
}

impl UNiagaraDataInterfaceBase {
    /// Compute object flags propagating `RF_Public` from public or template owners matching `BuildObjectFlagsForOwner`.
    pub fn build_object_flags_for_owner(
        owner_is_public: bool,
        owner_is_template: bool,
        default_flags: u32,
    ) -> u32 {
        if owner_is_public || owner_is_template {
            default_flags | RF_PUBLIC_FLAG
        } else {
            default_flags
        }
    }

    /// Sanitize `class_name` + `parameter_name` into a valid object name with lowercase CRC32 suffix on collision-prone chars matching `MakeObjectNameForParameter`.
    pub fn make_object_name_for_parameter(class_name: &str, parameter_name: &str) -> String {
        let mut raw = format!("{class_name}_{parameter_name}");
        let param_start = class_name.len() + 1;
        let mut found_namespace_dot = false;
        let mut replaced_other_char = false;
        let mut out = String::with_capacity(raw.len() + 9);
        for (idx, ch) in raw.drain(..).enumerate() {
            if INVALID_OBJECTNAME_CHARS.contains(ch) {
                if ch == '.' && idx >= param_start && !found_namespace_dot {
                    found_namespace_dot = true;
                } else {
                    replaced_other_char = true;
                }
                out.push('_');
            } else {
                out.push(ch);
            }
        }
        if replaced_other_char {
            let crc = crc32_ieee(parameter_name.to_ascii_lowercase().as_bytes());
            out.push_str(&format!("_{crc:08x}"));
        }
        out
    }

    /// Validate `query` against `available` DI signatures matching `ValidateFunction`.
    pub fn validate_function(
        available: &[FNiagaraDIFunctionSig],
        query: &FNiagaraDIFunctionSig,
    ) -> ENDIFunctionValidationResult {
        if available.iter().any(|s| s == query) {
            return ENDIFunctionValidationResult::Valid;
        }
        if available.iter().any(|s| s.name == query.name) {
            ENDIFunctionValidationResult::ParameterMismatch
        } else {
            ENDIFunctionValidationResult::UnknownFunction
        }
    }

    /// Format content-browser asset tag key stripping the `NiagaraDataInterface` prefix matching `GetAssetTagsForContext`.
    pub fn asset_tag_key(&self) -> String {
        self.class_name.replace("NiagaraDataInterface", "")
    }
}

/// Compute standard IEEE 802.3 CRC-32 matching UE `FCrc::StrCrc32`.
fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}
