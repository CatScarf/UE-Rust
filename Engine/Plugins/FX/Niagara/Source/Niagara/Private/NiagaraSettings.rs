use crate::niagara_data_interface_render_target2d::ENiagaraRt2DFormat;

/// Async GPU trace provider priority entry matching `ENDICollisionQuery_AsyncGpuTraceProvider`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENdiCollisionAsyncGpuTraceProvider {
    Hwrt,
    Gsdf,
    None,
}

/// Script compilation mode matching `ENiagaraCompilationMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraCompilationMode {
    Original,
    #[default]
    AsyncTasks,
    Verify,
}

/// Skeletal mesh GPU influence limit matching `ENDISkelMesh_GpuMaxInfluences`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENdiSkelMeshGpuMaxInfluences {
    AllowMax4,
    AllowMax8,
    #[default]
    Unlimited,
}

/// Project-wide Niagara plugin settings matching UE `UNiagaraSettings`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraSettings {
    pub position_pin_type_color: [f32; 4],
    pub async_gpu_trace_provider_order: Vec<ENdiCollisionAsyncGpuTraceProvider>,
    pub sim_cache_auxiliary_file_base_path: String,
    pub sim_cache_max_cpu_memory_volumetrics: i64,
    pub default_render_target_format: ENiagaraRt2DFormat,
    pub skel_mesh_gpu_max_influences: ENdiSkelMeshGpuMaxInfluences,
    pub compilation_mode: ENiagaraCompilationMode,
    pub enable_hlsl_2021: bool,
    pub additional_parameter_enums: Vec<String>,
    pub default_effect_type_path: Option<String>,
}

impl Default for UNiagaraSettings {
    /// Construct UE defaults matching `UNiagaraSettings::UNiagaraSettings`.
    fn default() -> Self {
        Self {
            position_pin_type_color: [1.0, 0.3, 1.0, 1.0],
            async_gpu_trace_provider_order: vec![
                ENdiCollisionAsyncGpuTraceProvider::Hwrt,
                ENdiCollisionAsyncGpuTraceProvider::Gsdf,
            ],
            sim_cache_auxiliary_file_base_path: "{project_dir}/Saved/NiagaraSimCache".to_string(),
            sim_cache_max_cpu_memory_volumetrics: 5000,
            default_render_target_format: ENiagaraRt2DFormat::RGBA16f,
            skel_mesh_gpu_max_influences: ENdiSkelMeshGpuMaxInfluences::Unlimited,
            compilation_mode: ENiagaraCompilationMode::AsyncTasks,
            enable_hlsl_2021: true,
            additional_parameter_enums: Vec::new(),
            default_effect_type_path: None,
        }
    }
}

impl UNiagaraSettings {
    /// Return settings category name matching `GetCategoryName`.
    pub fn get_category_name(&self) -> &'static str {
        "Plugins"
    }

    /// Register a unique enum parameter type matching `AddEnumParameterType`.
    pub fn add_enum_parameter_type(&mut self, enum_name: impl Into<String>) -> bool {
        let name = enum_name.into();
        if !self.additional_parameter_enums.contains(&name) {
            self.additional_parameter_enums.push(name);
            return true;
        }
        false
    }

    /// Replace deprecated `Verify` compilation mode with `AsyncTasks` (`FixupDeprecatedCompilationMode`).
    pub fn fixup_deprecated_compilation_mode(&mut self) -> bool {
        if self.compilation_mode == ENiagaraCompilationMode::Verify {
            self.compilation_mode = ENiagaraCompilationMode::AsyncTasks;
            return true;
        }
        false
    }
}
