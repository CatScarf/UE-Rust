use hashbrown::HashMap;

/// Sentinel fill byte written to uninitialized Niagara script memory (`NIAGARA_INVALID_MEMORY`).
pub const NIAGARA_INVALID_MEMORY: u8 = 0xBA;

/// Behavior applied to attributes not written by a Niagara script.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EUnusedAttributeBehaviour {
    #[default]
    Copy,
    Zero,
    None,
    MarkInvalid,
    PassThrough,
}

/// Ordering constraint of a Niagara module dependency.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraModuleDependencyType {
    #[default]
    PreDependency,
    PostDependency,
}

/// Script-scope constraint of a Niagara module dependency.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraModuleDependencyScriptConstraint {
    #[default]
    SameScript,
    AllScripts,
}

/// Library visibility of a Niagara script asset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraScriptLibraryVisibility {
    #[default]
    Invalid,
    Unexposed,
    Library,
    Hidden,
}

/// Execution usage classification matching UE `ENiagaraScriptUsage`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraScriptUsage {
    #[default]
    Function,
    Module,
    DynamicInput,
    ParticleSpawnScript,
    ParticleSpawnScriptInterpolated,
    ParticleUpdateScript,
    ParticleEventScript,
    ParticleSimulationStageScript,
    ParticleGPUComputeScript,
    EmitterSpawnScript,
    EmitterUpdateScript,
    SystemSpawnScript,
    SystemUpdateScript,
}

/// Interpolated spawn compilation mode matching UE `ENiagaraInterpolatedSpawnMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraInterpolatedSpawnMode {
    #[default]
    NoInterpolation,
    InterpolatedSpawn,
    InterpolatedSpawnWithPartialUpdate,
}

/// Compilation result status matching UE `ENiagaraScriptCompileStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraScriptCompileStatus {
    #[default]
    Unknown,
    Dirty,
    Error,
    UpToDate,
    UpToDateWithWarnings,
    Ignored,
}

/// Usage bitmask flags for `FNiagaraModuleDependency`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ENiagaraModuleDependencyUsage {
    None = 0,
    Spawn = 1,
    Update = 2,
    Event = 3,
    SimulationStage = 4,
}

/// Asset semantic version `(major, minor)` used by module dependency checks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FNiagaraAssetVersion {
    pub major_version: i32,
    pub minor_version: i32,
}

/// Dependency declared by a Niagara module script with version-range matching.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraModuleDependency {
    pub id: String,
    pub dependency_type: ENiagaraModuleDependencyType,
    pub script_constraint: ENiagaraModuleDependencyScriptConstraint,
    pub required_version: String,
    pub only_evaluate_in_script_usage: i32,
    pub description: String,
}

impl Default for FNiagaraModuleDependency {
    /// Construct a default pre-dependency evaluated across spawn, update, event, and sim stages.
    fn default() -> Self {
        let mask = (1 << (ENiagaraModuleDependencyUsage::Spawn as i32))
            | (1 << (ENiagaraModuleDependencyUsage::Update as i32))
            | (1 << (ENiagaraModuleDependencyUsage::Event as i32))
            | (1 << (ENiagaraModuleDependencyUsage::SimulationStage as i32));
        Self {
            id: String::new(),
            dependency_type: ENiagaraModuleDependencyType::PreDependency,
            script_constraint: ENiagaraModuleDependencyScriptConstraint::SameScript,
            required_version: String::new(),
            only_evaluate_in_script_usage: mask,
            description: String::new(),
        }
    }
}

impl FNiagaraModuleDependency {
    /// Evaluate whether `version` satisfies `"X.Y"`, `"X.Y+"`, or `"X.Y-A.B"` constraints.
    pub fn is_version_allowed(&self, version: FNiagaraAssetVersion) -> bool {
        let spec = self.required_version.trim();
        if spec.is_empty() {
            return true;
        }
        if let Some(min_str) = spec.strip_suffix('+') {
            return parse_version(min_str).is_some_and(|min_v| version >= min_v);
        }
        if let Some((min_str, max_str)) = spec.split_once('-') {
            return match (parse_version(min_str), parse_version(max_str)) {
                (Some(min_v), Some(max_v)) => version >= min_v && version <= max_v,
                _ => false,
            };
        }
        parse_version(spec).is_some_and(|exact| version == exact)
    }

    /// Return true when this dependency applies to the specified usage flag.
    pub fn applies_to_usage(&self, usage: ENiagaraModuleDependencyUsage) -> bool {
        if matches!(usage, ENiagaraModuleDependencyUsage::None) {
            return false;
        }
        (self.only_evaluate_in_script_usage & (1 << (usage as i32))) != 0
    }
}

/// Parse `"major.minor"` into an `FNiagaraAssetVersion`.
fn parse_version(text: &str) -> Option<FNiagaraAssetVersion> {
    let (maj, min) = text.trim().split_once('.')?;
    Some(FNiagaraAssetVersion {
        major_version: maj.trim().parse().ok()?,
        minor_version: min.trim().parse().ok()?,
    })
}

/// DDC lookup key for compiled VectorVM script output (`FNiagaraVMExecutableDataId`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FNiagaraVMExecutableDataId {
    pub compiler_version_id: u128,
    pub interpolated_spawn_mode: ENiagaraInterpolatedSpawnMode,
    pub script_usage_type_id: u128,
    pub script_usage_type: ENiagaraScriptUsage,
    pub b_disable_debug_switches: bool,
    pub b_requires_persistent_ids: bool,
    pub b_uses_rapid_iteration_params: bool,
    pub base_script_compile_hash: u64,
    pub additional_defines: Vec<String>,
}

impl FNiagaraVMExecutableDataId {
    /// Return true when both compiler version and base compile hash are populated.
    pub fn is_valid(&self) -> bool {
        self.compiler_version_id != 0 && self.base_script_compile_hash != 0
    }

    /// Clear compiler version and hash so the script will be recompiled.
    pub fn invalidate(&mut self) {
        self.compiler_version_id = 0;
        self.base_script_compile_hash = 0;
    }

    /// Return true when interpolated spawning is enabled for this executable ID.
    pub fn has_interpolated_parameters(&self) -> bool {
        !matches!(
            self.interpolated_spawn_mode,
            ENiagaraInterpolatedSpawnMode::NoInterpolation
        )
    }

    /// Format a deterministic DDC key string representing this executable ID.
    pub fn to_key_string(&self) -> String {
        format!(
            "{:032x}_{:016x}_{:?}_{}_{}_{}",
            self.compiler_version_id,
            self.base_script_compile_hash,
            self.script_usage_type,
            u8::from(self.has_interpolated_parameters()),
            u8::from(self.b_requires_persistent_ids),
            u8::from(self.b_uses_rapid_iteration_params),
        )
    }
}

/// VectorVM bytecode container with lossless run-length compression (`FNiagaraVMExecutableByteCode`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVMExecutableByteCode {
    data: Vec<u8>,
    uncompressed_size: i32,
}

impl FNiagaraVMExecutableByteCode {
    /// Return true when non-empty bytecode is stored.
    pub fn has_bytecode(&self) -> bool {
        !self.data.is_empty()
    }

    /// Return true when bytecode is currently stored in compressed form.
    pub fn is_compressed(&self) -> bool {
        self.uncompressed_size >= 0
    }

    /// Replace the bytecode buffer with uncompressed bytes.
    pub fn set_data(&mut self, bytes: Vec<u8>) {
        self.data = bytes;
        self.uncompressed_size = -1;
    }

    /// Clear stored bytecode and reset compression state.
    pub fn reset(&mut self) {
        self.data.clear();
        self.uncompressed_size = -1;
    }

    /// Return a slice of the stored bytes.
    pub fn get_data(&self) -> &[u8] {
        &self.data
    }

    /// Return the byte length of the currently stored payload.
    pub fn get_length(&self) -> usize {
        self.data.len()
    }

    /// Losslessly compress stored bytecode if compression reduces its size.
    pub fn compress(&mut self) -> bool {
        if self.data.is_empty() || self.is_compressed() {
            return false;
        }
        let encoded = rle_encode(&self.data);
        if encoded.len() >= self.data.len() {
            return false;
        }
        self.uncompressed_size = self.data.len() as i32;
        self.data = encoded;
        true
    }

    /// Restore compressed bytecode back to its original uncompressed bytes.
    pub fn uncompress(&mut self) -> bool {
        if !self.is_compressed() {
            return false;
        }
        let expected = self.uncompressed_size as usize;
        if let Some(decoded) = rle_decode(&self.data, expected) {
            self.data = decoded;
            self.uncompressed_size = -1;
            return true;
        }
        false
    }
}

/// Encode bytes with tagged run-length encoding (runs >= 3 or literal blocks up to 127).
fn rle_encode(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let mut run = 1;
        while i + run < input.len() && input[i + run] == input[i] && run < 127 {
            run += 1;
        }
        if run >= 3 {
            out.push(0x80 | (run as u8));
            out.push(input[i]);
            i += run;
        } else {
            let lit_start = i;
            let mut lit_len = 0;
            while i < input.len() && lit_len < 127 {
                let mut next_run = 1;
                while i + next_run < input.len() && input[i + next_run] == input[i] && next_run < 3
                {
                    next_run += 1;
                }
                if next_run >= 3 {
                    break;
                }
                i += 1;
                lit_len += 1;
            }
            out.push(lit_len as u8);
            out.extend_from_slice(&input[lit_start..lit_start + lit_len]);
        }
    }
    out
}

/// Decode tagged run-length encoded bytes and validate exact expected length.
fn rle_decode(input: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(expected_len);
    let mut i = 0;
    while i < input.len() {
        let tag = input[i];
        i += 1;
        if (tag & 0x80) != 0 {
            let count = (tag & 0x7F) as usize;
            let val = *input.get(i)?;
            i += 1;
            out.resize(out.len() + count, val);
        } else {
            let count = tag as usize;
            let slice = input.get(i..i + count)?;
            i += count;
            out.extend_from_slice(slice);
        }
    }
    (out.len() == expected_len).then_some(out)
}

/// Compiled VectorVM executable metadata mirroring UE `FNiagaraVMExecutableData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVMExecutableData {
    pub byte_code: FNiagaraVMExecutableByteCode,
    pub optimized_byte_code: FNiagaraVMExecutableByteCode,
    pub num_temp_registers: i32,
    pub num_user_ptr_params: i32,
    pub attributes: Vec<String>,
    pub last_compile_status: ENiagaraScriptCompileStatus,
    pub b_reads_attribute_data: bool,
    pub b_reads_significance_index: bool,
    pub b_needs_gpu_context_init: bool,
    pub b_requires_persistent_ids: bool,
    pub last_op_count: u32,
}

impl FNiagaraVMExecutableData {
    /// Return true when the script has valid compiled bytecode and no compile error.
    pub fn is_valid(&self) -> bool {
        self.byte_code.has_bytecode()
            && matches!(
                self.last_compile_status,
                ENiagaraScriptCompileStatus::UpToDate
                    | ENiagaraScriptCompileStatus::UpToDateWithWarnings
            )
    }

    /// Clear compiled bytecode and mark status unknown.
    pub fn reset(&mut self) {
        self.byte_code.reset();
        self.optimized_byte_code.reset();
        self.num_temp_registers = 0;
        self.num_user_ptr_params = 0;
        self.attributes.clear();
        self.last_compile_status = ENiagaraScriptCompileStatus::Unknown;
        self.last_op_count = 0;
    }
}

/// Compiled Niagara script asset mirroring UE `UNiagaraScript`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraScript {
    pub name: String,
    pub usage: ENiagaraScriptUsage,
    pub usage_id: u128,
    pub vm_executable_data_id: FNiagaraVMExecutableDataId,
    pub vm_executable_data: FNiagaraVMExecutableData,
    pub rapid_iteration_floats: HashMap<String, f32>,
    pub rapid_iteration_ints: HashMap<String, i32>,
    pub dependencies: Vec<FNiagaraModuleDependency>,
    pub library_visibility: ENiagaraScriptLibraryVisibility,
}

impl UNiagaraScript {
    /// Create a named Niagara script with the specified usage.
    pub fn new(name: impl Into<String>, usage: ENiagaraScriptUsage) -> Self {
        Self {
            name: name.into(),
            usage,
            ..Self::default()
        }
    }

    /// Return true when the script has valid compiled VM executable data ready to execute.
    pub fn is_ready_to_run(&self) -> bool {
        self.vm_executable_data.is_valid()
    }

    /// Return true when the script targets system spawn execution.
    pub fn is_system_spawn_script(&self) -> bool {
        self.usage == ENiagaraScriptUsage::SystemSpawnScript
    }

    /// Return true when the script targets system update execution.
    pub fn is_system_update_script(&self) -> bool {
        self.usage == ENiagaraScriptUsage::SystemUpdateScript
    }

    /// Return true when the script targets emitter spawn execution.
    pub fn is_emitter_spawn_script(&self) -> bool {
        self.usage == ENiagaraScriptUsage::EmitterSpawnScript
    }

    /// Return true when the script targets emitter update execution.
    pub fn is_emitter_update_script(&self) -> bool {
        self.usage == ENiagaraScriptUsage::EmitterUpdateScript
    }

    /// Return true when the script targets particle spawn (standard or interpolated).
    pub fn is_particle_spawn_script(&self) -> bool {
        matches!(
            self.usage,
            ENiagaraScriptUsage::ParticleSpawnScript
                | ENiagaraScriptUsage::ParticleSpawnScriptInterpolated
        )
    }

    /// Return true when the script targets particle update execution.
    pub fn is_particle_update_script(&self) -> bool {
        self.usage == ENiagaraScriptUsage::ParticleUpdateScript
    }

    /// Return true when the script targets particle event handling.
    pub fn is_particle_event_script(&self) -> bool {
        self.usage == ENiagaraScriptUsage::ParticleEventScript
    }

    /// Return true when the script targets a particle simulation stage.
    pub fn is_particle_simulation_stage_script(&self) -> bool {
        self.usage == ENiagaraScriptUsage::ParticleSimulationStageScript
    }

    /// Return true when the script is a standalone reusable module, function, or dynamic input.
    pub fn is_standalone_script(&self) -> bool {
        matches!(
            self.usage,
            ENiagaraScriptUsage::Function
                | ENiagaraScriptUsage::Module
                | ENiagaraScriptUsage::DynamicInput
        )
    }

    /// Return true when `self.usage` is equivalent to `other` (treating interpolated spawn as spawn).
    pub fn is_equivalent_usage(&self, other: ENiagaraScriptUsage) -> bool {
        if self.usage == other {
            return true;
        }
        matches!(
            (self.usage, other),
            (
                ENiagaraScriptUsage::ParticleSpawnScript,
                ENiagaraScriptUsage::ParticleSpawnScriptInterpolated
            ) | (
                ENiagaraScriptUsage::ParticleSpawnScriptInterpolated,
                ENiagaraScriptUsage::ParticleSpawnScript
            )
        )
    }

    /// Return true when this script usage can be executed on the GPU compute path.
    pub fn can_be_run_on_gpu(&self) -> bool {
        matches!(
            self.usage,
            ENiagaraScriptUsage::ParticleSpawnScript
                | ENiagaraScriptUsage::ParticleSpawnScriptInterpolated
                | ENiagaraScriptUsage::ParticleUpdateScript
                | ENiagaraScriptUsage::ParticleSimulationStageScript
                | ENiagaraScriptUsage::ParticleGPUComputeScript
        )
    }

    /// Invalidate cached compiled executable data and ID.
    pub fn invalidate_execution_ready_shared_data(&mut self) {
        self.vm_executable_data_id.invalidate();
        self.vm_executable_data.reset();
    }
}
