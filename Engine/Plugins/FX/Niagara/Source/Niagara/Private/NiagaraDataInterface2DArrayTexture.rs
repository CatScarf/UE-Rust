use crate::compiled_data::ENiagaraSimTarget;
use crate::niagara_data_interface::{FNiagaraDIFunctionSig, FNiagaraDISetShaderParametersContext};
use crate::niagara_data_interface_volume_texture::{
    ENiagaraSamplerFilter, ENiagaraTextureDimension,
};
use hashbrown::HashMap;

/// Template HLSL include path matching `UNiagaraDataInterface2DArrayTexture::TemplateShaderFilePath`.
pub const TEXTURE_2D_ARRAY_TEMPLATE_SHADER_PATH: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceTexture2DArrayTemplate.ush";
/// Function name for unfiltered texel loads matching `LoadTextureName`.
pub const ARRAY_LOAD_TEXTURE_NAME: &str = "LoadTexture";
/// Function name for bilinear red-channel gather matching `GatherRedTextureName`.
pub const ARRAY_GATHER_RED_TEXTURE_NAME: &str = "GatherRedTexture";
/// Function name for filtered slice sampling matching `SampleTextureName`.
pub const ARRAY_SAMPLE_TEXTURE_NAME: &str = "SampleTexture";
/// Function name for mip-0 array dimensions matching `TextureDimsName`.
pub const ARRAY_TEXTURE_DIMS_NAME: &str = "TextureDimensions";

/// Supported texture kind bound to `UNiagaraDataInterface2DArrayTexture`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ETexture2DArrayKind {
    Texture2DArray,
    TextureRenderTarget2DArray,
    Other,
}

/// 2D texture array descriptor bound to `UNiagaraDataInterface2DArrayTexture`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraTexture2DArrayAsset {
    pub asset_id: u64,
    pub kind: ETexture2DArrayKind,
    pub dimension: ENiagaraTextureDimension,
    pub size_x: i32,
    pub size_y: i32,
    pub slices: i32,
    pub sampler: ENiagaraSamplerFilter,
}

impl FNiagaraTexture2DArrayAsset {
    /// Check if this asset is a valid `UTexture2DArray` or `UTextureRenderTarget2DArray`.
    pub fn is_supported_array(&self) -> bool {
        matches!(
            self.kind,
            ETexture2DArrayKind::Texture2DArray | ETexture2DArrayKind::TextureRenderTarget2DArray
        )
    }

    /// Return `[size_x, size_y, slices]` matching UE `FIntVector(SizeX, SizeY, ArraySize/Slices)`.
    pub fn size_vector(&self) -> [i32; 3] {
        [self.size_x, self.size_y, self.slices]
    }
}

/// Game-thread per-instance state matching `FNDITexture2DArrayInstanceData_GameThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDITexture2DArrayInstanceDataGameThread {
    pub current_texture_id: Option<u64>,
    pub current_texture_size: [i32; 3],
    pub user_param_name: String,
}

/// Render-thread per-instance state matching `FNDITexture2DArrayInstanceData_RenderThread`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDITexture2DArrayInstanceDataRenderThread {
    pub texture_reference_id: Option<u64>,
    pub texture_dimension: Option<ENiagaraTextureDimension>,
    pub sampler_state: ENiagaraSamplerFilter,
    pub texture_size: [f32; 3],
    pub transient_rdg_texture_id: Option<u64>,
}

/// Shader parameters matching `UNiagaraDataInterface2DArrayTexture::FShaderParameters`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FTexture2DArrayShaderParameters {
    pub texture_size: [f32; 3],
    pub texture_rdg_id: u64,
    pub is_black_fallback: bool,
    pub sampler: ENiagaraSamplerFilter,
}

/// Render-thread proxy matching `FNiagaraDataInterfaceProxyTexture2DArray`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceProxyTexture2DArray {
    pub instance_data_rt: HashMap<u64, FNDITexture2DArrayInstanceDataRenderThread>,
}

impl FNiagaraDataInterfaceProxyTexture2DArray {
    /// Return zero RT push size matching `PerInstanceDataPassedToRenderThreadSize`.
    pub fn per_instance_data_passed_to_render_thread_size(&self) -> usize {
        0
    }

    /// Clear transient RDG reference on final post-simulate matching `PostSimulate`.
    pub fn post_simulate(&mut self, system_instance_id: u64, is_final_post_simulate: bool) {
        if is_final_post_simulate
            && let Some(inst) = self.instance_data_rt.get_mut(&system_instance_id)
        {
            inst.transient_rdg_texture_id = None;
        }
    }
}

/// Data Interface allowing GPU sampling of 2D texture arrays matching `UNiagaraDataInterface2DArrayTexture`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterface2DArrayTexture {
    pub texture: Option<FNiagaraTexture2DArrayAsset>,
    pub texture_user_parameter: String,
    pub instance_data_gt: HashMap<u64, FNDITexture2DArrayInstanceDataGameThread>,
    pub proxy: FNiagaraDataInterfaceProxyTexture2DArray,
}

impl UNiagaraDataInterface2DArrayTexture {
    /// Return true only for GPU compute simulation matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(target: ENiagaraSimTarget) -> bool {
        target == ENiagaraSimTarget::GPUComputeSim
    }

    /// Return true matching `HasPreSimulateTick`.
    pub fn has_pre_simulate_tick(&self) -> bool {
        true
    }

    /// Set the bound texture when `Some`, ignoring `None` matching `SetTexture`.
    pub fn set_texture(&mut self, texture: Option<FNiagaraTexture2DArrayAsset>) {
        if let Some(tex) = texture {
            self.texture = Some(tex);
        }
    }

    /// Compare two 2D array texture DIs matching `Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        let same_tex =
            self.texture.as_ref().map(|t| t.asset_id) == other.texture.as_ref().map(|t| t.asset_id);
        same_tex && self.texture_user_parameter == other.texture_user_parameter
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
            FNDITexture2DArrayInstanceDataGameThread {
                current_texture_id: None,
                current_texture_size: [0, 0, 0],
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

    /// Sync GT/RT texture array binding on change matching `PerInstanceTick`.
    pub fn per_instance_tick(
        &mut self,
        system_instance_id: u64,
        user_param_override: Option<&FNiagaraTexture2DArrayAsset>,
    ) -> bool {
        let resolved = user_param_override.or(self.texture.as_ref()).cloned();
        let Some(inst) = self.instance_data_gt.get_mut(&system_instance_id) else {
            return false;
        };
        let resolved_id = resolved.as_ref().map(|t| t.asset_id);
        if inst.current_texture_id != resolved_id
            && let Some(tex) = resolved
            && tex.is_supported_array()
        {
            let size = tex.size_vector();
            inst.current_texture_id = Some(tex.asset_id);
            inst.current_texture_size = size;
            let rt = self
                .proxy
                .instance_data_rt
                .entry(system_instance_id)
                .or_default();
            rt.texture_reference_id = Some(tex.asset_id);
            rt.texture_dimension = Some(tex.dimension);
            rt.sampler_state = tex.sampler;
            rt.texture_size = [size[0] as f32, size[1] as f32, size[2] as f32];
            rt.transient_rdg_texture_id = None;
        }
        false
    }

    /// Return mip-0 `[width, height, slices]` as floats matching `GetTextureDimensions`.
    pub fn get_texture_dimensions(&self, system_instance_id: u64) -> [f32; 3] {
        self.instance_data_gt
            .get(&system_instance_id)
            .map_or([0.0, 0.0, 0.0], |inst| {
                [
                    inst.current_texture_size[0] as f32,
                    inst.current_texture_size[1] as f32,
                    inst.current_texture_size[2] as f32,
                ]
            })
    }

    /// Populate GPU shader parameters and cache transient RDG handle matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        &mut self,
        system_instance_id: u64,
        ctx: &FNiagaraDISetShaderParametersContext,
        texture_param_offset: u16,
    ) -> FTexture2DArrayShaderParameters {
        if let Some(inst) = self.proxy.instance_data_rt.get_mut(&system_instance_id)
            && let Some(tex_ref_id) = inst.texture_reference_id
        {
            let mut rdg_id = 0u64;
            let mut is_black = false;
            if ctx.is_resource_bound(texture_param_offset) {
                if inst.transient_rdg_texture_id.is_none()
                    && inst.texture_dimension == Some(ENiagaraTextureDimension::Texture2DArray)
                {
                    inst.transient_rdg_texture_id = Some(tex_ref_id);
                }
                if let Some(cached) = inst.transient_rdg_texture_id {
                    rdg_id = cached;
                } else {
                    is_black = true;
                }
            }
            FTexture2DArrayShaderParameters {
                texture_size: inst.texture_size,
                texture_rdg_id: rdg_id,
                is_black_fallback: is_black,
                sampler: inst.sampler_state,
            }
        } else {
            FTexture2DArrayShaderParameters {
                texture_size: [0.0, 0.0, 0.0],
                texture_rdg_id: 0,
                is_black_fallback: true,
                sampler: ENiagaraSamplerFilter::Point,
            }
        }
    }

    /// Return all 4 exposed function signatures matching `GetFunctionsInternal`.
    pub fn get_functions_internal() -> Vec<FNiagaraDIFunctionSig> {
        vec![
            FNiagaraDIFunctionSig {
                name: ARRAY_LOAD_TEXTURE_NAME.to_string(),
                input_types: vec![
                    "2DArrayTexture".into(),
                    "Int".into(),
                    "Int".into(),
                    "Int".into(),
                    "Int".into(),
                ],
                output_types: vec!["Vec4".into()],
            },
            FNiagaraDIFunctionSig {
                name: ARRAY_GATHER_RED_TEXTURE_NAME.to_string(),
                input_types: vec!["2DArrayTexture".into(), "Vec3".into()],
                output_types: vec!["Vec4".into()],
            },
            FNiagaraDIFunctionSig {
                name: ARRAY_SAMPLE_TEXTURE_NAME.to_string(),
                input_types: vec!["2DArrayTexture".into(), "Vec3".into(), "Float".into()],
                output_types: vec!["Vec4".into()],
            },
            FNiagaraDIFunctionSig {
                name: ARRAY_TEXTURE_DIMS_NAME.to_string(),
                input_types: vec!["2DArrayTexture".into()],
                output_types: vec!["Vec3".into()],
            },
        ]
    }

    /// Check whether `function_name` is handled by the template HLSL matching `GetFunctionHLSL`.
    pub fn get_function_hlsl(function_name: &str) -> bool {
        matches!(
            function_name,
            ARRAY_LOAD_TEXTURE_NAME
                | ARRAY_GATHER_RED_TEXTURE_NAME
                | ARRAY_SAMPLE_TEXTURE_NAME
                | ARRAY_TEXTURE_DIMS_NAME
        )
    }
}
