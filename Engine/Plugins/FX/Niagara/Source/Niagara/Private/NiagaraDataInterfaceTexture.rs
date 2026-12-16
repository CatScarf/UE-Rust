use std::collections::BTreeMap;

/// HLSL template shader file matching `UNiagaraDataInterfaceTexture::TemplateShaderFilePath`.
pub const NDI_TEXTURE_TEMPLATE_SHADER: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceTextureTemplate.ush";

/// Function names exposed by `UNiagaraDataInterfaceTexture`.
pub const LOAD_TEXTURE2D_NAME: &str = "LoadTexture2D";
/// Gather red channel function name.
pub const GATHER_RED_TEXTURE2D_NAME: &str = "GatherRedTexture2D";
/// Sample texture 2D function name.
pub const SAMPLE_TEXTURE2D_NAME: &str = "SampleTexture2D";
/// Sample pseudo-volume texture function name.
pub const SAMPLE_PSEUDO_VOLUME_TEXTURE_NAME: &str = "SamplePseudoVolumeTexture";
/// Get texture dimensions function name.
pub const GET_TEXTURE_DIMENSIONS_NAME: &str = "GetTextureDimensions";
/// Get mip count function name.
pub const GET_NUM_MIP_LEVELS_NAME: &str = "GetNumMipLevels";

/// Function signature schema versions matching `FNDITextureFunctionVersion`.
pub const NDI_TEXTURE_VERSION_INITIAL: u32 = 0;
/// Function version that added `MipLevel` support.
pub const NDI_TEXTURE_VERSION_ADD_MIP_LEVEL: u32 = 1;
/// Latest texture DI function version.
pub const NDI_TEXTURE_VERSION_LATEST: u32 = NDI_TEXTURE_VERSION_ADD_MIP_LEVEL;

/// Texture metadata supplied by a bound `UTexture` asset or user parameter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraBoundTextureDesc {
    pub texture_id: u64,
    pub size: [i32; 2],
    pub mip_levels: i32,
    pub has_custom_sampler: bool,
}

/// Per-instance game-thread data matching `FNDITextureInstanceData_GameThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNdiTextureInstanceDataGameThread {
    pub user_param_name: String,
    pub current_texture_id: Option<u64>,
    pub current_texture_size: [i32; 2],
    pub current_texture_mip_levels: i32,
}

/// Per-instance render-thread data matching `FNDITextureInstanceData_RenderThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNdiTextureInstanceDataRenderThread {
    pub texture_id: Option<u64>,
    pub texture_size: [i32; 2],
    pub mip_levels: i32,
    pub uses_point_fallback_sampler: bool,
    pub transient_rdg_texture_id: Option<u64>,
}

/// Bound shader parameters produced by `SetShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNdiTextureShaderParameters {
    pub texture_size: [i32; 2],
    pub mip_levels: i32,
    pub bound_texture_id: Option<u64>,
    pub uses_black_fallback: bool,
    pub uses_point_sampler: bool,
}

/// Render-thread proxy matching `FNiagaraDataInterfaceProxyTexture`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceProxyTexture {
    pub instance_data_rt: BTreeMap<u64, FNdiTextureInstanceDataRenderThread>,
}

impl FNiagaraDataInterfaceProxyTexture {
    /// Clear transient RDG texture reference on final post-simulate (`PostSimulate`).
    pub fn post_simulate(&mut self, system_instance_id: u64, is_final_post_simulate: bool) {
        if is_final_post_simulate
            && let Some(data) = self.instance_data_rt.get_mut(&system_instance_id)
        {
            data.transient_rdg_texture_id = None;
        }
    }
}

/// Upgradeable function call descriptor matching `UpgradeFunctionCall`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FTextureFunctionCallInfo {
    pub name: String,
    pub function_version: u32,
    pub input_names: Vec<String>,
}

/// Texture 2D data interface matching UE `UNiagaraDataInterfaceTexture`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceTexture {
    pub default_texture: Option<FNiagaraBoundTextureDesc>,
    pub texture_user_parameter_name: String,
    pub proxy: FNiagaraDataInterfaceProxyTexture,
}

impl UNiagaraDataInterfaceTexture {
    /// Construct a texture data interface with optional default texture and user binding.
    pub fn new(
        default_texture: Option<FNiagaraBoundTextureDesc>,
        texture_user_parameter_name: impl Into<String>,
    ) -> Self {
        Self {
            default_texture,
            texture_user_parameter_name: texture_user_parameter_name.into(),
            proxy: FNiagaraDataInterfaceProxyTexture::default(),
        }
    }

    /// Initialize per-instance game-thread data matching `InitPerInstanceData`.
    pub fn init_per_instance_data(&self) -> FNdiTextureInstanceDataGameThread {
        FNdiTextureInstanceDataGameThread {
            user_param_name: self.texture_user_parameter_name.clone(),
            ..Default::default()
        }
    }

    /// Destroy per-instance game-thread and render-thread data matching `DestroyPerInstanceData`.
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.proxy.instance_data_rt.remove(&system_instance_id);
    }

    /// Resolve active texture and push updates to render-thread proxy when changed (`PerInstanceTick`).
    pub fn per_instance_tick(
        &mut self,
        system_instance_id: u64,
        instance_data: &mut FNdiTextureInstanceDataGameThread,
        user_param_override: Option<FNiagaraBoundTextureDesc>,
    ) -> bool {
        let resolved = user_param_override.or(self.default_texture);
        let (tex_id, size, mips, custom_sampler) = match resolved {
            Some(desc) => (
                Some(desc.texture_id),
                desc.size,
                desc.mip_levels.max(1),
                desc.has_custom_sampler,
            ),
            None => (None, [0, 0], 0, false),
        };

        if instance_data.current_texture_id != tex_id
            || instance_data.current_texture_size != size
            || instance_data.current_texture_mip_levels != mips
        {
            instance_data.current_texture_id = tex_id;
            instance_data.current_texture_size = size;
            instance_data.current_texture_mip_levels = mips;

            let rt_entry = self
                .proxy
                .instance_data_rt
                .entry(system_instance_id)
                .or_default();
            rt_entry.texture_id = tex_id;
            rt_entry.texture_size = size;
            rt_entry.mip_levels = mips;
            rt_entry.uses_point_fallback_sampler = !custom_sampler;
        }
        false
    }

    /// Evaluate CPU fallback sample returning UE magenta `(1, 0, 1, 1)` (`VMSampleTexture`).
    pub fn vm_sample_texture(&self, num_instances: usize) -> Vec<[f32; 4]> {
        vec![[1.0, 0.0, 1.0, 1.0]; num_instances]
    }

    /// Evaluate per-mip texture dimensions matching `VMGetTextureDimensions`.
    pub fn vm_get_texture_dimensions(
        &self,
        instance_data: &FNdiTextureInstanceDataGameThread,
        mip_levels: &[i32],
    ) -> Vec<[f32; 2]> {
        mip_levels
            .iter()
            .map(|&mip| {
                let shift = mip.clamp(0, 30) as u32;
                let w = (instance_data.current_texture_size[0] >> shift).max(1) as f32;
                let h = (instance_data.current_texture_size[1] >> shift).max(1) as f32;
                [w, h]
            })
            .collect()
    }

    /// Evaluate mip level count across instances matching `VMGetNumMipLevels`.
    pub fn vm_get_num_mip_levels(
        &self,
        instance_data: &FNdiTextureInstanceDataGameThread,
        num_instances: usize,
    ) -> Vec<i32> {
        vec![instance_data.current_texture_mip_levels; num_instances]
    }

    /// Return whether a GPU function name is supported matching `GetFunctionHLSL`.
    pub fn supports_function_hlsl(&self, function_name: &str) -> bool {
        matches!(
            function_name,
            LOAD_TEXTURE2D_NAME
                | GATHER_RED_TEXTURE2D_NAME
                | SAMPLE_TEXTURE2D_NAME
                | SAMPLE_PSEUDO_VOLUME_TEXTURE_NAME
                | GET_TEXTURE_DIMENSIONS_NAME
                | GET_NUM_MIP_LEVELS_NAME
        )
    }

    /// Upgrade legacy function signatures matching `UpgradeFunctionCall`.
    pub fn upgrade_function_call(call: &mut FTextureFunctionCallInfo) -> bool {
        if call.function_version < NDI_TEXTURE_VERSION_ADD_MIP_LEVEL {
            if call.name == SAMPLE_TEXTURE2D_NAME {
                call.input_names.push("MipLevel".to_string());
            } else if call.name == "TextureDimensions2D" {
                call.name = GET_TEXTURE_DIMENSIONS_NAME.to_string();
                call.input_names.push("MipLevel".to_string());
            }
        }
        let updated = call.function_version < NDI_TEXTURE_VERSION_LATEST;
        call.function_version = NDI_TEXTURE_VERSION_LATEST;
        updated
    }

    /// Populate GPU shader parameters for `system_instance_id` matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        &mut self,
        system_instance_id: u64,
        resource_bound: bool,
    ) -> FNdiTextureShaderParameters {
        if let Some(rt) = self.proxy.instance_data_rt.get_mut(&system_instance_id)
            && let Some(tex_id) = rt.texture_id
        {
            if resource_bound && rt.transient_rdg_texture_id.is_none() {
                rt.transient_rdg_texture_id = Some(tex_id);
            }
            return FNdiTextureShaderParameters {
                texture_size: rt.texture_size,
                mip_levels: rt.mip_levels,
                bound_texture_id: if resource_bound {
                    rt.transient_rdg_texture_id
                } else {
                    None
                },
                uses_black_fallback: false,
                uses_point_sampler: rt.uses_point_fallback_sampler,
            };
        }
        FNdiTextureShaderParameters {
            texture_size: [0, 0],
            mip_levels: 0,
            bound_texture_id: None,
            uses_black_fallback: true,
            uses_point_sampler: true,
        }
    }
}
