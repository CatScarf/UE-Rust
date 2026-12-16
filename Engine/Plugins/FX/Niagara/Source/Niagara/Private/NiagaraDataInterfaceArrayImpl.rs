use crate::niagara_data_interface::FNiagaraDIFunctionSig;
use crate::niagara_data_interface_rw::INDEX_NONE_U32;
use crate::niagara_gpu_instance_count_manager::FNiagaraGPUInstanceCountManager;
use hashbrown::HashMap;

/// Read-only HLSL template path matching `FNiagaraDataInterfaceArrayImplInternal::HLSLReadTemplateFile`.
pub const HLSL_READ_TEMPLATE_FILE: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceArrayTemplate.ush";
/// Read-write HLSL template path matching `FNiagaraDataInterfaceArrayImplInternal::HLSLReadWriteTemplateFile`.
pub const HLSL_READ_WRITE_TEMPLATE_FILE: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceArrayRWTemplate.ush";

/// Array DI function version enum matching `FNiagaraDataInterfaceArrayImplInternal::FFunctionVersion`.
pub const ARRAY_FUNCTION_VERSION_INITIAL: u32 = 0;
/// Version that added `SkipSet` to `SetArrayElem` and renamed legacy array nodes.
pub const ARRAY_FUNCTION_VERSION_ADD_OPTIONAL_EXECUTE_TO_SET: u32 = 1;
/// Latest array DI function version.
pub const ARRAY_FUNCTION_VERSION_LATEST: u32 = ARRAY_FUNCTION_VERSION_ADD_OPTIONAL_EXECUTE_TO_SET;

/// Array DI function names matching `FNiagaraDataInterfaceArrayImplInternal::Function_*Name`.
pub const FN_LENGTH: &str = "Length";
pub const FN_IS_VALID_INDEX: &str = "IsValidIndex";
pub const FN_LAST_INDEX: &str = "LastIndex";
pub const FN_GET: &str = "Get";
pub const FN_CLEAR: &str = "Clear";
pub const FN_RESIZE: &str = "Resize";
pub const FN_RESIZE_AND_FILL: &str = "ResizeAndFill";
pub const FN_SET_ARRAY_ELEM: &str = "SetArrayElem";
pub const FN_ADD: &str = "Add";
pub const FN_REMOVE_LAST_ELEM: &str = "RemoveLastElem";
pub const FN_ATOMIC_ADD: &str = "AtomicAdd";
pub const FN_ATOMIC_MIN: &str = "AtomicMin";
pub const FN_ATOMIC_MAX: &str = "AtomicMax";

/// Pixel format subset supported by GPU array DI buffers matching `GetDummyReadSRV`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENDIArrayPixelFormat {
    G32R32F,
    A32B32G32R32F,
    R32Sint,
    R8Uint,
    R32Float,
}

impl ENDIArrayPixelFormat {
    /// Return block byte stride matching `GPixelFormats[PixelFormat].BlockBytes`.
    pub fn block_bytes(self) -> u32 {
        match self {
            Self::G32R32F => 8,
            Self::A32B32G32R32F => 16,
            Self::R32Sint | Self::R32Float => 4,
            Self::R8Uint => 1,
        }
    }

    /// Return dummy SRV label matching `FNDIArrayInstanceData_RenderThreadBase::GetDummyReadSRV`.
    pub fn dummy_read_srv_name(self) -> &'static str {
        match self {
            Self::G32R32F => "DummyFloat2Buffer",
            Self::A32B32G32R32F => "DummyFloat4Buffer",
            Self::R32Sint => "DummyIntBuffer",
            Self::R8Uint => "DummyUIntBuffer",
            Self::R32Float => "DummyFloatBuffer",
        }
    }
}

/// RHI access state returned by `GetCountBufferRHIAccess`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENDIArrayRhiAccess {
    SrvCompute,
    UavCompute,
    CountBufferDefaultState,
}

/// Versioned array DI function signature for upgrade testing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraArrayFunctionSignature {
    pub sig: FNiagaraDIFunctionSig,
    pub function_version: u32,
    pub requires_exec_pin: bool,
    pub supports_cpu: bool,
    pub supports_gpu: bool,
    pub system_and_emitter_only: bool,
}

/// Static helpers matching UE `FNiagaraDataInterfaceArrayImplInternal`.
pub struct FNiagaraDataInterfaceArrayImplInternal;

impl FNiagaraDataInterfaceArrayImplInternal {
    /// Build immutable, mutable, and optional atomic function signatures matching `GetFunctions`.
    pub fn get_functions(
        di_type: &str,
        value_type: &str,
        supports_cpu: bool,
        supports_gpu: bool,
        supports_atomic_ops: bool,
    ) -> Vec<FNiagaraArrayFunctionSignature> {
        let mut out = Vec::with_capacity(13);
        let mk = |name: &str,
                  inputs: Vec<String>,
                  outputs: Vec<String>,
                  exec_pin: bool,
                  cpu: bool,
                  sys_emit_only: bool| FNiagaraArrayFunctionSignature {
            sig: FNiagaraDIFunctionSig {
                name: name.to_string(),
                input_types: inputs,
                output_types: outputs,
            },
            function_version: ARRAY_FUNCTION_VERSION_LATEST,
            requires_exec_pin: exec_pin,
            supports_cpu: cpu,
            supports_gpu,
            system_and_emitter_only: sys_emit_only,
        };

        out.push(mk(
            FN_LENGTH,
            vec![di_type.into()],
            vec!["Int".into()],
            false,
            true,
            false,
        ));
        out.push(mk(
            FN_IS_VALID_INDEX,
            vec![di_type.into(), "Int".into()],
            vec!["Bool".into()],
            false,
            true,
            false,
        ));
        out.push(mk(
            FN_LAST_INDEX,
            vec![di_type.into()],
            vec!["Int".into()],
            false,
            true,
            false,
        ));
        out.push(mk(
            FN_GET,
            vec![di_type.into(), "Int".into()],
            vec![value_type.into()],
            false,
            supports_cpu,
            false,
        ));

        out.push(mk(
            FN_CLEAR,
            vec![di_type.into()],
            Vec::new(),
            true,
            supports_cpu,
            true,
        ));
        out.push(mk(
            FN_RESIZE,
            vec![di_type.into(), "Int".into()],
            Vec::new(),
            true,
            supports_cpu,
            true,
        ));
        out.push(mk(
            FN_RESIZE_AND_FILL,
            vec![
                di_type.into(),
                "Int".into(),
                "Bool".into(),
                value_type.into(),
            ],
            Vec::new(),
            true,
            supports_cpu,
            true,
        ));
        out.push(mk(
            FN_SET_ARRAY_ELEM,
            vec![
                di_type.into(),
                "Bool".into(),
                "Int".into(),
                value_type.into(),
            ],
            Vec::new(),
            true,
            supports_cpu,
            false,
        ));
        out.push(mk(
            FN_ADD,
            vec![di_type.into(), "Bool".into(), value_type.into()],
            Vec::new(),
            true,
            supports_cpu,
            false,
        ));
        out.push(mk(
            FN_REMOVE_LAST_ELEM,
            vec![di_type.into(), "Bool".into()],
            vec![value_type.into(), "Bool".into()],
            true,
            supports_cpu,
            false,
        ));

        if supports_atomic_ops {
            for atomic_fn in [FN_ATOMIC_ADD, FN_ATOMIC_MIN, FN_ATOMIC_MAX] {
                out.push(mk(
                    atomic_fn,
                    vec![
                        di_type.into(),
                        "Bool".into(),
                        "Int".into(),
                        value_type.into(),
                    ],
                    vec![value_type.into(), value_type.into()],
                    true,
                    supports_cpu,
                    false,
                ));
            }
        }
        out
    }

    /// Upgrade legacy array DI function signatures matching `UpgradeFunctionCall`.
    pub fn upgrade_function_call(func: &mut FNiagaraArrayFunctionSignature) -> bool {
        if func.function_version == ARRAY_FUNCTION_VERSION_LATEST {
            return false;
        }
        if func.function_version < ARRAY_FUNCTION_VERSION_ADD_OPTIONAL_EXECUTE_TO_SET {
            const RENAMES: [(&str, &str); 7] = [
                ("GetNum", FN_LENGTH),
                ("GetValue", FN_GET),
                ("Reset", FN_CLEAR),
                ("SetNum", FN_RESIZE),
                ("SetValue", FN_SET_ARRAY_ELEM),
                ("PushValue", FN_ADD),
                ("PopValue", FN_REMOVE_LAST_ELEM),
            ];
            for (old_name, new_name) in RENAMES {
                if func.sig.name == old_name {
                    func.sig.name = new_name.to_string();
                    break;
                }
            }
            if func.sig.name == FN_SET_ARRAY_ELEM {
                let insert_idx = 1.min(func.sig.input_types.len());
                func.sig.input_types.insert(insert_idx, "Bool".to_string());
            }
        }
        func.function_version = ARRAY_FUNCTION_VERSION_LATEST;
        true
    }

    /// Return true when `function_name` mutates the array matching `IsRWFunction`.
    pub fn is_rw_function(function_name: &str) -> bool {
        matches!(
            function_name,
            FN_CLEAR
                | FN_RESIZE
                | FN_RESIZE_AND_FILL
                | FN_SET_ARRAY_ELEM
                | FN_ADD
                | FN_REMOVE_LAST_ELEM
                | FN_ATOMIC_ADD
                | FN_ATOMIC_MIN
                | FN_ATOMIC_MAX
        )
    }

    /// Select count buffer access matching `GetCountBufferRHIAccess`.
    pub fn get_count_buffer_rhi_access(is_last_dispatch_group: bool) -> ENDIArrayRhiAccess {
        if is_last_dispatch_group {
            ENDIArrayRhiAccess::CountBufferDefaultState
        } else {
            ENDIArrayRhiAccess::UavCompute
        }
    }
}

/// Per-frame GPU array SimCache entry matching `FNDIArraySimCacheDataFrame`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNDIArraySimCacheDataFrame {
    pub num_elements: u32,
    pub data_offset: usize,
}

/// Deduplicated SimCache buffer backing array DI frames matching `UNDIArraySimCacheData`.
#[derive(Clone, Debug, Default)]
pub struct UNDIArraySimCacheData {
    pub gpu_frame_data: Vec<FNDIArraySimCacheDataFrame>,
    pub raw_blob: Vec<u8>,
    dedup_offsets: HashMap<Vec<u8>, usize>,
}

impl UNDIArraySimCacheData {
    /// Deduplicate `slice` in `raw_blob` and return its byte offset matching `FindOrAddData`.
    pub fn find_or_add_data(&mut self, slice: &[u8]) -> usize {
        if let Some(&offset) = self.dedup_offsets.get(slice) {
            return offset;
        }
        let offset = self.raw_blob.len();
        self.raw_blob.extend_from_slice(slice);
        self.dedup_offsets.insert(slice.to_vec(), offset);
        offset
    }
}

/// Render-thread GPU array buffer state matching `FNDIArrayInstanceData_RenderThreadBase`.
#[derive(Clone, Debug)]
pub struct FNDIArrayInstanceDataRenderThreadBase {
    pub default_elements: i32,
    pub num_elements: i32,
    pub count_offset: u32,
    pub array_num_bytes: u32,
    pub is_read_only: bool,
    pub has_uav: bool,
    pub has_srv: bool,
    pub pixel_format: Option<ENDIArrayPixelFormat>,
    pub backing_bytes: Vec<u8>,
}

impl Default for FNDIArrayInstanceDataRenderThreadBase {
    /// Construct an uninitialized render-thread array buffer descriptor.
    fn default() -> Self {
        Self {
            default_elements: 0,
            num_elements: -1,
            count_offset: INDEX_NONE_U32,
            array_num_bytes: 0,
            is_read_only: true,
            has_uav: false,
            has_srv: false,
            pixel_format: None,
            backing_bytes: Vec::new(),
        }
    }
}

impl FNDIArrayInstanceDataRenderThreadBase {
    /// Initialize GPU buffer state and acquire an instance counter entry for RW arrays matching `Initialize`.
    pub fn initialize(
        &mut self,
        count_manager: &mut FNiagaraGPUInstanceCountManager,
        default_elements: i32,
        rw_gpu_array: bool,
    ) {
        self.default_elements = 0;
        self.num_elements = -1;
        self.count_offset = INDEX_NONE_U32;
        self.is_read_only = !rw_gpu_array;
        if rw_gpu_array {
            self.default_elements = default_elements;
            self.count_offset = count_manager.acquire_entry();
        }
    }

    /// Resize GPU buffer with +1 default sentinel slot and update count entry matching `UpdateDataInternal`.
    pub fn update_data_internal(
        &mut self,
        count_manager: &mut FNiagaraGPUInstanceCountManager,
        array_num: u32,
        new_num_elements: i32,
        element_size: u32,
        pixel_format: ENDIArrayPixelFormat,
    ) {
        if new_num_elements != self.num_elements {
            self.num_elements = new_num_elements;
            self.array_num_bytes = ((new_num_elements.max(0) as u32) + 1) * element_size;
            self.pixel_format = Some(pixel_format);
            self.has_srv = true;
            self.has_uav = !self.is_read_only;
            self.backing_bytes.resize(self.array_num_bytes as usize, 0);
        }
        if self.count_offset != INDEX_NONE_U32 {
            count_manager.set_count(self.count_offset, array_num);
        }
    }

    /// Release GPU backing buffer and reset byte counter matching `ReleaseData`.
    pub fn release_data(&mut self) {
        self.backing_bytes.clear();
        self.has_srv = false;
        self.has_uav = false;
        self.array_num_bytes = 0;
    }

    /// Free counter entry and release GPU buffer matching `~FNDIArrayInstanceData_RenderThreadBase`.
    pub fn destroy(&mut self, count_manager: &mut FNiagaraGPUInstanceCountManager) {
        if self.count_offset != INDEX_NONE_U32 {
            count_manager.free_entry(&mut self.count_offset);
        }
        self.release_data();
    }

    /// Write current GPU array contents into a SimCache frame matching `SimCacheWriteFrame`.
    pub fn sim_cache_write_frame(
        &self,
        count_manager: &FNiagaraGPUInstanceCountManager,
        cache_data: &mut UNDIArraySimCacheData,
        frame_index: usize,
        array_type_size: usize,
    ) {
        if self.array_num_bytes == 0 {
            return;
        }
        if cache_data.gpu_frame_data.len() <= frame_index {
            cache_data
                .gpu_frame_data
                .resize(frame_index + 1, FNDIArraySimCacheDataFrame::default());
        }
        let num_elements = if self.is_read_only {
            self.num_elements.max(0) as u32
        } else {
            count_manager.get_count(self.count_offset)
        };
        let byte_len = (num_elements as usize) * array_type_size;
        let data_offset = if num_elements > 0 && byte_len <= self.backing_bytes.len() {
            cache_data.find_or_add_data(&self.backing_bytes[..byte_len])
        } else {
            0
        };
        cache_data.gpu_frame_data[frame_index] = FNDIArraySimCacheDataFrame {
            num_elements,
            data_offset,
        };
    }
}
