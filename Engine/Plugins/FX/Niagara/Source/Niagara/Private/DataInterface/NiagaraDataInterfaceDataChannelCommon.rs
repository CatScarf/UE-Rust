use std::sync::{Arc, OnceLock};

use hashbrown::HashMap;
use parking_lot::RwLock;

use crate::compiled_data::{FNiagaraDataSetCompiledData, FNiagaraVariableBase};

/// Canonical Data Channel DI function names matching `NDIDataChannelUtilities`.
pub const FN_GET_NDC_SPAWN_DATA: &str = "GetNDCSpawnData";
pub const FN_SPAWN_CONDITIONAL: &str = "SpawnConditional";
pub const FN_SPAWN_DIRECT: &str = "SpawnDirect";
pub const FN_WRITE: &str = "Write";

/// Element allocation mode for Data Channel write DIs (`ENiagaraDataChannelAllocationMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraDataChannelAllocationMode {
    #[default]
    Static,
    Dynamic,
}

/// Scalar register plane type (`ENiagaraBaseTypes`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ENiagaraBaseTypes {
    Half = 0,
    #[default]
    Float = 1,
    Int32 = 2,
    Bool = 3,
}

/// Function call signature metadata on a Data Channel DI (`FNDIDataChannelFunctionInfo`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDIDataChannelFunctionInfo {
    pub function_name: String,
    pub inputs: Vec<FNiagaraVariableBase>,
    pub outputs: Vec<FNiagaraVariableBase>,
}

impl FNDIDataChannelFunctionInfo {
    /// Compute a deterministic 32-bit FNV-1a hash of the function name and parameter lists.
    pub fn compute_hash(&self) -> u32 {
        let mut h: u32 = 2_166_136_261;
        fnv_mix_str(&mut h, &self.function_name);
        for v in &self.inputs {
            fnv_mix_str(&mut h, &v.name);
            fnv_mix_str(&mut h, &v.type_name);
        }
        fnv_mix_u32(&mut h, 0xFF);
        for v in &self.outputs {
            fnv_mix_str(&mut h, &v.name);
            fnv_mix_str(&mut h, &v.type_name);
        }
        h
    }

    /// Return true when two distinct function infos collide to the same layout hash.
    pub fn check_hash_conflict(&self, other: &Self) -> bool {
        self.compute_hash() == other.compute_hash() && self != other
    }
}

/// Bit-packed mapping between one VM function register and one dataset register.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FNDIDataChannelRegisterBinding {
    dataset_register_index: u32,
    packed_func_reg_and_type: u32,
}

impl FNDIDataChannelRegisterBinding {
    pub const REGISTER_BITS: u32 = 30;
    pub const REGISTER_MASK: u32 = (1u32 << Self::REGISTER_BITS) - 1;

    /// Pack function register index (30 bits) and scalar data type (2 bits).
    pub const fn new(
        function_register_index: u32,
        dataset_register_index: u32,
        data_type: ENiagaraBaseTypes,
    ) -> Self {
        let packed = (function_register_index & Self::REGISTER_MASK)
            | ((data_type as u32) << Self::REGISTER_BITS);
        Self {
            dataset_register_index,
            packed_func_reg_and_type: packed,
        }
    }

    /// Return the target dataset component register index.
    pub const fn get_dataset_register_index(self) -> u32 {
        self.dataset_register_index
    }

    /// Return the source/destination VM function register index.
    pub const fn get_function_register_index(self) -> u32 {
        self.packed_func_reg_and_type & Self::REGISTER_MASK
    }

    /// Unpack the scalar register plane type.
    pub const fn get_data_type(self) -> ENiagaraBaseTypes {
        match self.packed_func_reg_and_type >> Self::REGISTER_BITS {
            0 => ENiagaraBaseTypes::Half,
            1 => ENiagaraBaseTypes::Float,
            2 => ENiagaraBaseTypes::Int32,
            _ => ENiagaraBaseTypes::Bool,
        }
    }
}

/// Compiled mapping between a Data Channel DI VM function and a dataset layout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDIDataChannelFunctionToDataSetBinding {
    pub vm_register_bindings: Vec<FNDIDataChannelRegisterBinding>,
    pub num_float_components: u32,
    pub num_int32_components: u32,
    pub num_half_components: u32,
    pub function_layout_hash: u32,
    pub dataset_layout_hash: u32,
}

impl FNDIDataChannelFunctionToDataSetBinding {
    /// Build register bindings mapping `func_info` parameters into `dataset_layout`.
    pub fn build(
        func_info: &FNDIDataChannelFunctionInfo,
        dataset_layout: &FNiagaraDataSetCompiledData,
    ) -> (Self, Vec<FNiagaraVariableBase>) {
        let mut binding = Self {
            vm_register_bindings: Vec::new(),
            num_float_components: 0,
            num_int32_components: 0,
            num_half_components: 0,
            function_layout_hash: func_info.compute_hash(),
            dataset_layout_hash: compute_dataset_layout_hash(dataset_layout),
        };
        let mut missing = Vec::new();
        for param in func_info.inputs.iter().chain(func_info.outputs.iter()) {
            let Some(var_idx) = dataset_layout
                .variables
                .iter()
                .position(|v| v.name == param.name)
            else {
                missing.push(param.clone());
                continue;
            };
            let layout = &dataset_layout.variable_layouts[var_idx];
            let ds_var = &dataset_layout.variables[var_idx];
            for c in 0..ds_var.layout_info.float_components {
                let ds_reg = layout.get_float_component_start() + c;
                let fn_reg = binding.num_float_components;
                binding.num_float_components += 1;
                binding
                    .vm_register_bindings
                    .push(FNDIDataChannelRegisterBinding::new(
                        fn_reg,
                        ds_reg,
                        ENiagaraBaseTypes::Float,
                    ));
            }
            for c in 0..ds_var.layout_info.int32_components {
                let ds_reg = layout.get_int32_component_start() + c;
                let fn_reg = binding.num_int32_components;
                binding.num_int32_components += 1;
                binding
                    .vm_register_bindings
                    .push(FNDIDataChannelRegisterBinding::new(
                        fn_reg,
                        ds_reg,
                        ENiagaraBaseTypes::Int32,
                    ));
            }
            for c in 0..ds_var.layout_info.half_components {
                let ds_reg = layout.get_half_component_start() + c;
                let fn_reg = binding.num_half_components;
                binding.num_half_components += 1;
                binding
                    .vm_register_bindings
                    .push(FNDIDataChannelRegisterBinding::new(
                        fn_reg,
                        ds_reg,
                        ENiagaraBaseTypes::Half,
                    ));
            }
        }
        (binding, missing)
    }

    /// Return true when bound against a non-empty dataset layout.
    pub fn is_valid(&self) -> bool {
        self.dataset_layout_hash != 0
    }
}

/// Process-wide cache deduplicating Data Channel function-to-dataset bindings.
#[derive(Default)]
pub struct FNDIDataChannelLayoutManager {
    map: RwLock<HashMap<u32, Arc<FNDIDataChannelFunctionToDataSetBinding>>>,
}

static GLOBAL_LAYOUT_MANAGER: OnceLock<FNDIDataChannelLayoutManager> = OnceLock::new();

impl FNDIDataChannelLayoutManager {
    /// Return the global singleton `FNDIDataChannelLayoutManager`.
    pub fn get() -> &'static Self {
        GLOBAL_LAYOUT_MANAGER.get_or_init(Self::default)
    }

    /// Clear all cached layout bindings.
    pub fn reset(&self) {
        self.map.write().clear();
    }

    /// Compute the combined cache key for `(func_info, dataset_layout)`.
    pub fn get_layout_key(
        func_info: &FNDIDataChannelFunctionInfo,
        dataset_layout: &FNiagaraDataSetCompiledData,
    ) -> u32 {
        let a = func_info.compute_hash();
        let b = compute_dataset_layout_hash(dataset_layout);
        a ^ b
            .wrapping_add(0x9e37_79b9)
            .wrapping_add(a << 6)
            .wrapping_add(a >> 2)
    }

    /// Retrieve a cached binding or build and cache a fresh one.
    pub fn get_layout_info(
        &self,
        func_info: &FNDIDataChannelFunctionInfo,
        dataset_layout: &FNiagaraDataSetCompiledData,
    ) -> (
        Arc<FNDIDataChannelFunctionToDataSetBinding>,
        Vec<FNiagaraVariableBase>,
    ) {
        let key = Self::get_layout_key(func_info, dataset_layout);
        if let Some(existing) = self.map.read().get(&key) {
            return (Arc::clone(existing), Vec::new());
        }
        let (built, missing) =
            FNDIDataChannelFunctionToDataSetBinding::build(func_info, dataset_layout);
        let arc = Arc::new(built);
        self.map.write().insert(key, Arc::clone(&arc));
        (arc, missing)
    }
}

/// Compile-time metadata collected across scripts accessing a Data Channel DI.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDIDataChannelCompiledData {
    pub function_info: Vec<FNDIDataChannelFunctionInfo>,
    pub total_params: u32,
    pub b_used_by_cpu: bool,
    pub b_used_by_gpu: bool,
    pub b_needs_spawn_data_table: bool,
    pub b_spawns_particles: bool,
    pub b_calls_write: bool,
}

impl FNDIDataChannelCompiledData {
    /// Register a VM function invocation and update write/spawn flags.
    pub fn add_function_info(&mut self, info: FNDIDataChannelFunctionInfo) -> usize {
        if info.function_name == FN_WRITE {
            self.b_calls_write = true;
        }
        if info.function_name == FN_SPAWN_CONDITIONAL || info.function_name == FN_SPAWN_DIRECT {
            self.b_spawns_particles = true;
        }
        self.b_used_by_cpu = true;
        self.total_params += (info.inputs.len() + info.outputs.len()) as u32;
        if let Some(existing) = self.function_info.iter().position(|f| f == &info) {
            return existing;
        }
        self.function_info.push(info);
        self.function_info.len() - 1
    }

    /// Find the index of a matching function signature in `function_info`.
    pub fn find_function_info_index(
        &self,
        name: &str,
        inputs: &[FNiagaraVariableBase],
        outputs: &[FNiagaraVariableBase],
    ) -> Option<usize> {
        self.function_info
            .iter()
            .position(|f| f.function_name == name && f.inputs == inputs && f.outputs == outputs)
    }
}

/// Sort Data Channel parameter lists deterministically by `(name, type_name)`.
pub fn sort_parameters(params: &mut [FNiagaraVariableBase]) {
    params.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.type_name.cmp(&b.type_name))
    });
}

/// Compute a stable non-zero layout hash over a compiled dataset's variable names and counts.
fn compute_dataset_layout_hash(layout: &FNiagaraDataSetCompiledData) -> u32 {
    if layout.variables.is_empty() {
        return 0;
    }
    let mut h: u32 = 2_166_136_261;
    for v in &layout.variables {
        fnv_mix_str(&mut h, &v.name);
        fnv_mix_str(&mut h, &v.type_name);
        fnv_mix_u32(&mut h, v.layout_info.float_components);
        fnv_mix_u32(&mut h, v.layout_info.int32_components);
        fnv_mix_u32(&mut h, v.layout_info.half_components);
    }
    h.max(1)
}

/// Mix a string into a running FNV-1a 32-bit hash.
fn fnv_mix_str(h: &mut u32, s: &str) {
    for &b in s.as_bytes() {
        *h ^= u32::from(b);
        *h = h.wrapping_mul(16_777_619);
    }
}

/// Mix a `u32` word into a running FNV-1a 32-bit hash.
fn fnv_mix_u32(h: &mut u32, v: u32) {
    for b in v.to_le_bytes() {
        *h ^= u32::from(b);
        *h = h.wrapping_mul(16_777_619);
    }
}
