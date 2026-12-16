use crate::compiled_data::{
    ENiagaraSimTarget, FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};

/// Source dataset mode for Niagara particle renderers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRendererSourceDataMode {
    #[default]
    Particles = 0,
    Emitter = 1,
}

/// Motion vector generation behavior matching `ENiagaraRendererMotionVectorSetting`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRendererMotionVectorSetting {
    #[default]
    AutoDetect = 0,
    Precise = 1,
    Approximate = 2,
    Disable = 3,
}

/// Sort key precision preference matching `ENiagaraRendererSortPrecision`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRendererSortPrecision {
    #[default]
    Default = 0,
    Low = 1,
    High = 2,
}

/// GPU translucent read latency matching `ENiagaraRendererGpuTranslucentLatency`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRendererGpuTranslucentLatency {
    #[default]
    ProjectDefault = 0,
    Immediate = 1,
    Latent = 2,
}

/// Renderer attribute binding matching `FNiagaraVariableAttributeBinding`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraVariableAttributeBinding {
    pub param_map_bindable_variable: FNiagaraVariableBase,
    pub data_set_variable: FNiagaraVariableBase,
    pub root_variable: FNiagaraVariableBase,
    pub source_mode: ENiagaraRendererSourceDataMode,
}

impl FNiagaraVariableAttributeBinding {
    /// Construct a particle attribute binding initialized to `name` and layout `layout_info`.
    pub fn new_particle(name: &str, type_name: &str, layout_info: FNiagaraTypeLayoutInfo) -> Self {
        let bare = name.strip_prefix("Particles.").unwrap_or(name);
        let param_name = format!("Particles.{bare}");
        let param_var = FNiagaraVariableBase {
            name: param_name.clone(),
            type_name: type_name.to_string(),
            layout_info,
        };
        let ds_var = FNiagaraVariableBase {
            name: bare.to_string(),
            type_name: type_name.to_string(),
            layout_info,
        };
        Self {
            param_map_bindable_variable: param_var.clone(),
            data_set_variable: ds_var,
            root_variable: param_var,
            source_mode: ENiagaraRendererSourceDataMode::Particles,
        }
    }

    /// Construct an emitter or user attribute binding initialized to `name`.
    pub fn new_emitter(name: &str, type_name: &str, layout_info: FNiagaraTypeLayoutInfo) -> Self {
        let var = FNiagaraVariableBase {
            name: name.to_string(),
            type_name: type_name.to_string(),
            layout_info,
        };
        Self {
            param_map_bindable_variable: var.clone(),
            data_set_variable: var.clone(),
            root_variable: var,
            source_mode: ENiagaraRendererSourceDataMode::Emitter,
        }
    }

    /// Derive a previous-frame binding from `src` by prefixing `Previous` under its namespace.
    pub fn set_as_previous_value(
        &mut self,
        src: &Self,
        source_mode: ENiagaraRendererSourceDataMode,
    ) {
        self.source_mode = source_mode;
        let prev_param = format!("{}.Previous", src.param_map_bindable_variable.name);
        let prev_ds = format!("{}.Previous", src.data_set_variable.name);
        self.param_map_bindable_variable = FNiagaraVariableBase {
            name: prev_param,
            type_name: src.param_map_bindable_variable.type_name.clone(),
            layout_info: src.param_map_bindable_variable.layout_info,
        };
        self.data_set_variable = FNiagaraVariableBase {
            name: prev_ds,
            type_name: src.data_set_variable.type_name.clone(),
            layout_info: src.data_set_variable.layout_info,
        };
        self.root_variable = src.root_variable.clone();
    }

    /// Return whether this binding names a non-empty parameter or dataset attribute.
    pub fn is_valid(&self) -> bool {
        !self.data_set_variable.name.is_empty() || !self.param_map_bindable_variable.name.is_empty()
    }

    /// Return whether this binding resolves against per-particle dataset storage.
    pub fn is_particle_binding(&self) -> bool {
        self.source_mode == ENiagaraRendererSourceDataMode::Particles
            && !self.data_set_variable.name.is_empty()
    }

    /// Return the primary bindable attribute name.
    pub fn get_name(&self) -> &str {
        if !self.data_set_variable.name.is_empty() {
            &self.data_set_variable.name
        } else {
            &self.param_map_bindable_variable.name
        }
    }

    /// Return the dataset variable used for renderer layout binding.
    pub fn get_data_set_bindable_variable(&self) -> &FNiagaraVariableBase {
        &self.data_set_variable
    }

    /// Return the parameter-map variable used for external parameter binding.
    pub fn get_param_map_bindable_variable(&self) -> &FNiagaraVariableBase {
        &self.param_map_bindable_variable
    }

    /// Rebind this attribute after changing source mode between particle and emitter.
    pub fn cache_values(&mut self, source_mode: ENiagaraRendererSourceDataMode) {
        self.source_mode = source_mode;
    }
}

/// Packing descriptor for one vertex-factory attribute matching `FNiagaraRendererVariableInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraRendererVariableInfo {
    pub dataset_offset: u16,
    pub gpu_buffer_offset: u16,
    pub num_components: i32,
    pub b_upload: bool,
    pub b_half_type: bool,
}

impl FNiagaraRendererVariableInfo {
    /// Sentinel offset representing an unbound attribute (`0xffff`).
    pub const INVALID_OFFSET: u16 = 0xffff;

    /// Construct a packed variable info entry with explicit dataset and GPU offsets.
    pub fn new(
        dataset_offset: i32,
        gpu_buffer_offset: i32,
        num_components: i32,
        b_upload: bool,
        b_half_type: bool,
    ) -> Self {
        let encode = |v: i32| -> u16 {
            if v < 0 || v >= i32::from(Self::INVALID_OFFSET) {
                Self::INVALID_OFFSET
            } else {
                v as u16
            }
        };
        Self {
            dataset_offset: encode(dataset_offset),
            gpu_buffer_offset: encode(gpu_buffer_offset),
            num_components,
            b_upload,
            b_half_type,
        }
    }

    /// Resolve a variable directly from compiled dataset metadata without CPU repack.
    pub fn from_compiled_data(
        compiled_data: &FNiagaraDataSetCompiledData,
        variable: &FNiagaraVariableBase,
    ) -> Self {
        let Some(index) = compiled_data
            .variables
            .iter()
            .position(|v| v.name == variable.name)
        else {
            return Self::default();
        };
        let Some(layout) = compiled_data.variable_layouts.get(index) else {
            return Self::default();
        };
        if layout.get_num_float_components() > 0 {
            let start = layout.get_float_component_start() as i32;
            Self::new(
                start,
                start,
                layout.get_num_float_components() as i32,
                false,
                false,
            )
        } else if layout.get_num_half_components() > 0 {
            let start = layout.get_half_component_start() as i32;
            Self::new(
                start,
                start,
                layout.get_num_half_components() as i32,
                false,
                true,
            )
        } else if layout.get_num_int32_components() > 0 {
            let start = layout.get_int32_component_start() as i32;
            Self::new(
                start,
                start,
                layout.get_num_int32_components() as i32,
                false,
                false,
            )
        } else {
            Self::default()
        }
    }

    /// Return the raw dataset component start index, or `-1` when unbound.
    pub fn get_raw_dataset_offset(&self) -> i32 {
        if self.dataset_offset == Self::INVALID_OFFSET {
            -1
        } else {
            i32::from(self.dataset_offset)
        }
    }

    /// Return the dataset offset with bit 31 set for half-float attributes, or `-1` when unbound.
    pub fn get_encoded_dataset_offset(&self) -> i32 {
        if self.dataset_offset == Self::INVALID_OFFSET {
            -1
        } else if self.b_half_type {
            (u32::from(self.dataset_offset) | (1u32 << 31)) as i32
        } else {
            i32::from(self.dataset_offset)
        }
    }

    /// Return the raw packed GPU buffer component offset, or `-1` when unbound.
    pub fn get_raw_gpu_offset(&self) -> i32 {
        if self.gpu_buffer_offset == Self::INVALID_OFFSET {
            -1
        } else {
            i32::from(self.gpu_buffer_offset)
        }
    }

    /// Return the GPU offset with bit 31 set for half-float attributes, or `-1` when unbound.
    pub fn get_gpu_offset(&self) -> i32 {
        if self.gpu_buffer_offset == Self::INVALID_OFFSET {
            -1
        } else if self.b_half_type {
            (u32::from(self.gpu_buffer_offset) | (1u32 << 31)) as i32
        } else {
            i32::from(self.gpu_buffer_offset)
        }
    }

    /// Return how many scalar components this variable spans.
    pub fn get_num_components(&self) -> i32 {
        self.num_components
    }

    /// Return whether CPU-to-GPU upload must copy this variable into the render buffer.
    pub fn should_upload(&self) -> bool {
        self.b_upload
    }

    /// Return whether this variable is encoded as 16-bit half floats.
    pub fn is_half_type(&self) -> bool {
        self.b_half_type
    }
}

impl Default for FNiagaraRendererVariableInfo {
    fn default() -> Self {
        Self {
            dataset_offset: Self::INVALID_OFFSET,
            gpu_buffer_offset: Self::INVALID_OFFSET,
            num_components: 0,
            b_upload: false,
            b_half_type: false,
        }
    }
}

/// Vertex-factory attribute upload table matching `FNiagaraRendererLayout`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraRendererLayout {
    vf_variables_gt: Vec<FNiagaraRendererVariableInfo>,
    vf_variables_rt: Vec<FNiagaraRendererVariableInfo>,
    total_float_components_gt: u16,
    total_float_components_rt: u16,
    total_half_components_gt: u16,
    total_half_components_rt: u16,
}

impl FNiagaraRendererLayout {
    /// Reset and allocate `num_variables` unbound slots on the game-thread table.
    pub fn initialize(&mut self, num_variables: usize) {
        self.vf_variables_gt.clear();
        self.vf_variables_gt
            .resize(num_variables, FNiagaraRendererVariableInfo::default());
        self.total_float_components_gt = 0;
        self.total_half_components_gt = 0;
    }

    /// Bind one dataset variable into slot `vf_var_offset`, deduplicating duplicate uploads.
    pub fn set_variable(
        &mut self,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
        variable: &FNiagaraVariableBase,
        vf_var_offset: usize,
    ) -> bool {
        let Some(data) = compiled_data else {
            return false;
        };
        if vf_var_offset >= self.vf_variables_gt.len() {
            return false;
        }
        let Some(var_index) = data
            .variables
            .iter()
            .position(|candidate| candidate.name == variable.name)
        else {
            self.vf_variables_gt[vf_var_offset] = FNiagaraRendererVariableInfo::default();
            return false;
        };
        let ds_var = &data.variables[var_index];
        let Some(ds_layout) = data.variable_layouts.get(var_index) else {
            self.vf_variables_gt[vf_var_offset] = FNiagaraRendererVariableInfo::default();
            return false;
        };
        let b_half = ds_layout.get_num_half_components() > 0 || ds_var.is_half_type();
        let num_components = if b_half {
            ds_layout.get_num_half_components() as i32
        } else {
            ds_layout.get_num_float_components() as i32
        };
        if num_components <= 0 {
            self.vf_variables_gt[vf_var_offset] = FNiagaraRendererVariableInfo::default();
            return false;
        }
        let offset = if b_half {
            ds_layout.get_half_component_start() as i32
        } else {
            ds_layout.get_float_component_start() as i32
        };
        let mut gpu_location = offset;
        let mut b_upload = true;
        if let Some(existing) = self
            .vf_variables_gt
            .iter()
            .find(|info| i32::from(info.dataset_offset) == offset && info.b_half_type == b_half)
        {
            gpu_location = existing.get_raw_gpu_offset();
            b_upload = false;
        } else {
            let total_ref = if b_half {
                &mut self.total_half_components_gt
            } else {
                &mut self.total_float_components_gt
            };
            if data.sim_target == ENiagaraSimTarget::CPUSim {
                gpu_location = i32::from(*total_ref);
            }
            *total_ref = total_ref.saturating_add(num_components as u16);
        }
        self.vf_variables_gt[vf_var_offset] = FNiagaraRendererVariableInfo::new(
            offset,
            gpu_location,
            num_components,
            b_upload,
            b_half,
        );
        true
    }

    /// Bind a renderer attribute binding if it resolves to particle dataset storage.
    pub fn set_variable_from_binding(
        &mut self,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
        binding: &FNiagaraVariableAttributeBinding,
        vf_var_offset: usize,
    ) -> bool {
        if binding.is_particle_binding() {
            self.set_variable(
                compiled_data,
                binding.get_data_set_bindable_variable(),
                vf_var_offset,
            )
        } else {
            false
        }
    }

    /// Publish game-thread layout state to the render-thread mirror.
    pub fn finalize(&mut self) {
        self.vf_variables_rt = self.vf_variables_gt.clone();
        self.total_float_components_rt = self.total_float_components_gt;
        self.total_half_components_rt = self.total_half_components_gt;
    }

    /// Return game-thread variable descriptors.
    pub fn get_vf_variables_gt(&self) -> &[FNiagaraRendererVariableInfo] {
        &self.vf_variables_gt
    }

    /// Return finalized render-thread variable descriptors.
    pub fn get_vf_variables_rt(&self) -> &[FNiagaraRendererVariableInfo] {
        &self.vf_variables_rt
    }

    /// Return game-thread packed float component count.
    pub fn get_total_float_components_gt(&self) -> u32 {
        u32::from(self.total_float_components_gt)
    }

    /// Return finalized render-thread packed float component count.
    pub fn get_total_float_components_rt(&self) -> u32 {
        u32::from(self.total_float_components_rt)
    }

    /// Return game-thread packed half component count.
    pub fn get_total_half_components_gt(&self) -> u32 {
        u32::from(self.total_half_components_gt)
    }

    /// Return finalized render-thread packed half component count.
    pub fn get_total_half_components_rt(&self) -> u32 {
        u32::from(self.total_half_components_rt)
    }

    /// Estimate dynamic memory footprint of variable descriptor storage in bytes.
    pub fn get_allocated_size(&self) -> usize {
        (self.vf_variables_gt.len() + self.vf_variables_rt.len())
            * core::mem::size_of::<FNiagaraRendererVariableInfo>()
    }
}

/// Shared base renderer configuration fields matching `UNiagaraRendererProperties`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraRendererPropertiesBase {
    pub sort_order_hint: i32,
    pub motion_vector_setting: ENiagaraRendererMotionVectorSetting,
    pub b_is_enabled: bool,
    pub b_allow_in_cull_proxies: bool,
    pub renderer_enabled_binding: FNiagaraVariableAttributeBinding,
}

impl Default for FNiagaraRendererPropertiesBase {
    fn default() -> Self {
        Self {
            sort_order_hint: 0,
            motion_vector_setting: ENiagaraRendererMotionVectorSetting::AutoDetect,
            b_is_enabled: true,
            b_allow_in_cull_proxies: true,
            renderer_enabled_binding: FNiagaraVariableAttributeBinding::default(),
        }
    }
}

impl FNiagaraRendererPropertiesBase {
    /// Return whether precise previous-frame attribute bindings are required for motion vectors.
    pub fn needs_precise_motion_vectors(&self, renderer_supports_precise: bool) -> bool {
        renderer_supports_precise
            && matches!(
                self.motion_vector_setting,
                ENiagaraRendererMotionVectorSetting::Precise
                    | ENiagaraRendererMotionVectorSetting::AutoDetect
            )
    }
}

/// Build the 16-bit packed dynamic parameter valid mask matching `UNiagaraRendererProperties`.
pub fn get_dynamic_parameter_combined_channel_mask(
    param0_name: Option<&str>,
    param1_name: Option<&str>,
    param2_name: Option<&str>,
    param3_name: Option<&str>,
) -> u32 {
    let mut mask = 0u32;
    for (idx, name) in [param0_name, param1_name, param2_name, param3_name]
        .into_iter()
        .enumerate()
    {
        if name.is_some_and(|s| !s.is_empty()) {
            mask |= 0xFu32 << (idx * 4);
        }
    }
    mask
}
