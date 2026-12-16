use crate::compiled_data::ENiagaraSimTarget;
use crate::niagara_data_interface::FNiagaraDIFunctionSig;
use crate::niagara_data_interface_volume_texture::ENiagaraSamplerFilter;
use hashbrown::HashMap;

/// Template HLSL include path matching `UNiagaraDataInterfaceVirtualTextureSample::TemplateShaderFilePath`.
pub const VT_SAMPLE_TEMPLATE_SHADER_PATH: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceVirtualTextureSampleTemplate.ush";
/// Function name for 2D virtual texture sampling matching `SampleTexture2DName`.
pub const VT_SAMPLE_TEXTURE_2D_NAME: &str = "SampleTexture2D";
/// Function name for mip-level dimension lookup matching `GetTextureDimensionsName`.
pub const VT_GET_TEXTURE_DIMENSIONS_NAME: &str = "GetTextureDimensions";
/// Function name for mip count query matching `GetNumMipLevelsName`.
pub const VT_GET_NUM_MIP_LEVELS_NAME: &str = "GetNumMipLevels";

/// Virtual texture asset kind matching `UTexture2D` / `UTextureRenderTarget2D` / other checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EVirtualTextureSourceKind {
    Texture2D,
    TextureRenderTarget2D,
    Other,
}

/// Allocated virtual texture GPU handle descriptor matching `IAllocatedVirtualTexture`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FAllocatedVirtualTextureDesc {
    pub physical_texture_srv_id: u64,
    pub page_table_texture_0_id: u64,
    pub page_table_texture_1_id: Option<u64>,
    pub sampler: ENiagaraSamplerFilter,
    pub packed_page_table_uniform: [[u32; 4]; 2],
    pub packed_uniform: [u32; 4],
}

/// Virtual texture asset snapshot evaluated in `PerInstanceTick`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraVirtualTextureAsset {
    pub asset_id: u64,
    pub kind: EVirtualTextureSourceKind,
    pub surface_width: i32,
    pub surface_height: i32,
    pub num_mips: i32,
    pub is_currently_virtual_textured: bool,
    pub is_valid_low_level: bool,
    pub is_fully_streamed_in: bool,
    pub has_pending_init_or_streaming: bool,
    pub is_compiling: bool,
    pub allocated_vt: Option<FAllocatedVirtualTextureDesc>,
}

/// Game-thread per-instance state matching `FNDIVirtualTextureInstanceData_GameThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDIVirtualTextureInstanceDataGameThread {
    pub current_texture_id: Option<u64>,
    pub current_texture_size: [i32; 2],
    pub current_texture_mip_levels: i32,
    pub user_param_name: String,
}

/// Render-thread per-instance state matching `FNDIVirtualTextureSampleInstanceData_RenderThread`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNDIVirtualTextureSampleInstanceDataRenderThread {
    pub physical_texture_srv_id: u64,
    pub page_table_texture_0_id: u64,
    pub page_table_texture_1_id: u64,
    pub has_sampler: bool,
    pub sampler: ENiagaraSamplerFilter,
    pub vt_packed_page_table_uniform: [[u32; 4]; 2],
    pub vt_packed_uniform: [u32; 4],
    pub texture_size: [i32; 2],
    pub mip_levels: i32,
}

impl FNDIVirtualTextureSampleInstanceDataRenderThread {
    /// Return true when physical SRV, both page tables, and sampler are valid matching `IsValid`.
    pub fn is_valid(&self) -> bool {
        self.physical_texture_srv_id != 0
            && self.page_table_texture_0_id != 0
            && self.page_table_texture_1_id != 0
            && self.has_sampler
    }
}

/// Shader parameters matching `UNiagaraDataInterfaceVirtualTextureSample::FShaderParameters`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FVirtualTextureSampleShaderParameters {
    pub texture_size: [i32; 2],
    pub mip_levels: i32,
    pub physical_texture_srv_id: u64,
    pub page_table_texture_0_id: u64,
    pub page_table_texture_1_id: u64,
    pub sampler: ENiagaraSamplerFilter,
    pub vt_packed_page_table_uniform: [[u32; 4]; 2],
    pub vt_packed_uniform: [u32; 4],
    pub is_black_fallback: bool,
}

/// Render-thread proxy matching `FNiagaraDataInterfaceProxyVirtualTextureSample`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceProxyVirtualTextureSample {
    pub instance_data_rt: HashMap<u64, FNDIVirtualTextureSampleInstanceDataRenderThread>,
}

/// Virtual texture sampling DI matching UE `UNiagaraDataInterfaceVirtualTextureSample`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceVirtualTextureSample {
    pub texture: Option<FNiagaraVirtualTextureAsset>,
    pub texture_user_parameter: String,
    pub instance_data_gt: HashMap<u64, FNDIVirtualTextureInstanceDataGameThread>,
    pub proxy: FNiagaraDataInterfaceProxyVirtualTextureSample,
}

impl UNiagaraDataInterfaceVirtualTextureSample {
    /// Return true only for GPU compute simulation matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(target: ENiagaraSimTarget) -> bool {
        target == ENiagaraSimTarget::GPUComputeSim
    }

    /// Compare two virtual texture sample DIs matching `Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.texture.as_ref().map(|t| t.asset_id) == other.texture.as_ref().map(|t| t.asset_id)
            && self.texture_user_parameter == other.texture_user_parameter
    }

    /// Copy configuration into `destination` matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) -> bool {
        destination.texture = self.texture.clone();
        destination.texture_user_parameter = self.texture_user_parameter.clone();
        true
    }

    /// Initialize per-instance GT state matching `InitPerInstanceData`.
    pub fn init_per_instance_data(&mut self, system_instance_id: u64) -> bool {
        self.instance_data_gt.insert(
            system_instance_id,
            FNDIVirtualTextureInstanceDataGameThread {
                current_texture_id: None,
                current_texture_size: [0, 0],
                current_texture_mip_levels: 0,
                user_param_name: self.texture_user_parameter.clone(),
            },
        );
        true
    }

    /// Destroy per-instance GT and RT state matching `DestroyPerInstanceData`.
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.instance_data_gt.remove(&system_instance_id);
        self.proxy.instance_data_rt.remove(&system_instance_id);
    }

    /// Validate virtual texture readiness and push RT page table handles matching `PerInstanceTick`.
    pub fn per_instance_tick(
        &mut self,
        system_instance_id: u64,
        user_param_override: Option<&FNiagaraVirtualTextureAsset>,
        black_texture_id: u64,
    ) -> bool {
        let resolved = user_param_override.or(self.texture.as_ref()).cloned();
        let Some(inst) = self.instance_data_gt.get_mut(&system_instance_id) else {
            return false;
        };

        let valid_tex = resolved.filter(|t| {
            t.is_currently_virtual_textured
                && t.is_valid_low_level
                && t.is_fully_streamed_in
                && !t.has_pending_init_or_streaming
                && !t.is_compiling
        });

        if let Some(tex) = valid_tex {
            let mips = match tex.kind {
                EVirtualTextureSourceKind::Texture2D
                | EVirtualTextureSourceKind::TextureRenderTarget2D => tex.num_mips,
                EVirtualTextureSourceKind::Other => 1,
            };
            let size = [tex.surface_width, tex.surface_height];
            inst.current_texture_id = Some(tex.asset_id);
            inst.current_texture_size = size;
            inst.current_texture_mip_levels = mips;

            let mut rt = FNDIVirtualTextureSampleInstanceDataRenderThread::default();
            if let Some(alloc) = tex.allocated_vt {
                rt.physical_texture_srv_id = alloc.physical_texture_srv_id;
                rt.page_table_texture_0_id = alloc.page_table_texture_0_id;
                rt.page_table_texture_1_id =
                    alloc.page_table_texture_1_id.unwrap_or(black_texture_id);
                rt.has_sampler = true;
                rt.sampler = alloc.sampler;
                rt.vt_packed_page_table_uniform = alloc.packed_page_table_uniform;
                rt.vt_packed_uniform = alloc.packed_uniform;
                rt.texture_size = size;
                rt.mip_levels = mips;
            }
            self.proxy.instance_data_rt.insert(system_instance_id, rt);
        } else {
            inst.current_texture_id = None;
            inst.current_texture_size = [0, 0];
            inst.current_texture_mip_levels = 0;
            self.proxy.instance_data_rt.insert(
                system_instance_id,
                FNDIVirtualTextureSampleInstanceDataRenderThread::default(),
            );
        }
        false
    }

    /// Return mip-shifted dimensions clamped to at least 1 matching `VMGetTextureDimensions`.
    pub fn vm_get_texture_dimensions(&self, system_instance_id: u64, mip_level: i32) -> [f32; 2] {
        let Some(inst) = self.instance_data_gt.get(&system_instance_id) else {
            return [1.0, 1.0];
        };
        let shift = mip_level.clamp(0, 30) as u32;
        [
            (inst.current_texture_size[0] >> shift).max(1) as f32,
            (inst.current_texture_size[1] >> shift).max(1) as f32,
        ]
    }

    /// Return current mip level count matching `VMGetNumMipLevels`.
    pub fn vm_get_num_mip_levels(&self, system_instance_id: u64) -> i32 {
        self.instance_data_gt
            .get(&system_instance_id)
            .map_or(0, |inst| inst.current_texture_mip_levels)
    }

    /// Populate GPU shader parameters with black-texture fallback matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        &self,
        system_instance_id: u64,
        black_texture_id: u64,
    ) -> FVirtualTextureSampleShaderParameters {
        if let Some(inst) = self.proxy.instance_data_rt.get(&system_instance_id)
            && inst.is_valid()
        {
            FVirtualTextureSampleShaderParameters {
                texture_size: inst.texture_size,
                mip_levels: inst.mip_levels,
                physical_texture_srv_id: inst.physical_texture_srv_id,
                page_table_texture_0_id: inst.page_table_texture_0_id,
                page_table_texture_1_id: inst.page_table_texture_1_id,
                sampler: inst.sampler,
                vt_packed_page_table_uniform: inst.vt_packed_page_table_uniform,
                vt_packed_uniform: inst.vt_packed_uniform,
                is_black_fallback: false,
            }
        } else {
            FVirtualTextureSampleShaderParameters {
                texture_size: [0, 0],
                mip_levels: 0,
                physical_texture_srv_id: black_texture_id,
                page_table_texture_0_id: black_texture_id,
                page_table_texture_1_id: black_texture_id,
                sampler: ENiagaraSamplerFilter::Point,
                vt_packed_page_table_uniform: [[0; 4]; 2],
                vt_packed_uniform: [0; 4],
                is_black_fallback: true,
            }
        }
    }

    /// Return exposed function signatures matching `GetFunctionsInternal`.
    pub fn get_functions_internal() -> Vec<FNiagaraDIFunctionSig> {
        vec![
            FNiagaraDIFunctionSig {
                name: VT_SAMPLE_TEXTURE_2D_NAME.to_string(),
                input_types: vec!["VirtualTextureSample".into(), "Vec2".into(), "Float".into()],
                output_types: vec!["Vec4".into()],
            },
            FNiagaraDIFunctionSig {
                name: VT_GET_TEXTURE_DIMENSIONS_NAME.to_string(),
                input_types: vec!["VirtualTextureSample".into(), "Int".into()],
                output_types: vec!["Vec2".into()],
            },
            FNiagaraDIFunctionSig {
                name: VT_GET_NUM_MIP_LEVELS_NAME.to_string(),
                input_types: vec!["VirtualTextureSample".into()],
                output_types: vec!["Int".into()],
            },
        ]
    }

    /// Check GPU template HLSL support matching `GetFunctionHLSL`.
    pub fn get_function_hlsl(function_name: &str) -> bool {
        matches!(
            function_name,
            VT_SAMPLE_TEXTURE_2D_NAME | VT_GET_TEXTURE_DIMENSIONS_NAME | VT_GET_NUM_MIP_LEVELS_NAME
        )
    }
}
