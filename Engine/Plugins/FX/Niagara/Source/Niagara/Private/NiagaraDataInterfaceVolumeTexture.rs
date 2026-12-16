use crate::compiled_data::ENiagaraSimTarget;
use crate::niagara_data_interface::{FNiagaraDIFunctionSig, FNiagaraDISetShaderParametersContext};
use hashbrown::HashMap;

/// Template HLSL include path matching `UNiagaraDataInterfaceVolumeTexture::TemplateShaderFilePath`.
pub const VOLUME_TEXTURE_TEMPLATE_SHADER_PATH: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceVolumeTextureTemplate.ush";
/// HLSL/VM function name for unfiltered voxel reads matching `LoadVolumeTextureName`.
pub const LOAD_VOLUME_TEXTURE_NAME: &str = "LoadVolumeTexture";
/// HLSL/VM function name for filtered volume sampling matching `SampleVolumeTextureName`.
pub const SAMPLE_VOLUME_TEXTURE_NAME: &str = "SampleVolumeTexture";
/// HLSL/VM function name for mip-0 texture dimensions matching `TextureDimsName`.
pub const VOLUME_TEXTURE_DIMS_NAME: &str = "TextureDimensions3D";

/// Supported texture kind bound to `UNiagaraDataInterfaceVolumeTexture`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EVolumeTextureKind {
    VolumeTexture,
    TextureRenderTargetVolume,
    Other,
}

/// RHI texture dimension enum matching UE `ETextureDimension` for volume/array/cube checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENiagaraTextureDimension {
    Texture2D,
    Texture2DArray,
    Texture3D,
    TextureCube,
}

/// Sampler filter mode mirroring `TStaticSamplerState<SF_Point>` fallback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSamplerFilter {
    #[default]
    Point,
    Bilinear,
    Trilinear,
}

/// Texture descriptor bound to a volume texture data interface.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraVolumeTextureAsset {
    pub asset_id: u64,
    pub kind: EVolumeTextureKind,
    pub dimension: ENiagaraTextureDimension,
    pub size: [i32; 3],
    pub sampler: ENiagaraSamplerFilter,
    pub voxels: Vec<[f32; 4]>,
}

impl FNiagaraVolumeTextureAsset {
    /// Check if this asset is a valid `UVolumeTexture` or `UTextureRenderTargetVolume`.
    pub fn is_supported_volume(&self) -> bool {
        matches!(
            self.kind,
            EVolumeTextureKind::VolumeTexture | EVolumeTextureKind::TextureRenderTargetVolume
        )
    }

    /// Sample a clamped voxel at integer `(x, y, z)` coordinates.
    pub fn load_voxel(&self, x: i32, y: i32, z: i32) -> [f32; 4] {
        let (sx, sy, sz) = (self.size[0], self.size[1], self.size[2]);
        if sx <= 0 || sy <= 0 || sz <= 0 || self.voxels.is_empty() {
            return [0.0, 0.0, 0.0, 0.0];
        }
        let cx = x.clamp(0, sx - 1) as usize;
        let cy = y.clamp(0, sy - 1) as usize;
        let cz = z.clamp(0, sz - 1) as usize;
        let idx = (cz * sy as usize + cy) * sx as usize + cx;
        self.voxels
            .get(idx)
            .copied()
            .unwrap_or([0.0, 0.0, 0.0, 0.0])
    }
}

/// Game-thread per-instance state matching `FNDIVolumeTextureInstanceData_GameThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDIVolumeTextureInstanceDataGameThread {
    pub current_texture_id: Option<u64>,
    pub current_texture_size: [i32; 3],
    pub user_param_name: String,
}

/// Render-thread per-instance state matching `FNDIVolumeTextureInstanceData_RenderThread`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNDIVolumeTextureInstanceDataRenderThread {
    pub texture_reference_id: Option<u64>,
    pub texture_dimension: Option<ENiagaraTextureDimension>,
    pub sampler_state: ENiagaraSamplerFilter,
    pub texture_size: [f32; 3],
    pub transient_rdg_texture_id: Option<u64>,
}

/// Shader parameter struct matching `UNiagaraDataInterfaceVolumeTexture::FShaderParameters`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FVolumeTextureShaderParameters {
    pub texture_size: [f32; 3],
    pub texture_rdg_id: u64,
    pub is_black_fallback: bool,
    pub sampler: ENiagaraSamplerFilter,
}

/// Render-thread proxy matching `FNiagaraDataInterfaceProxyVolumeTexture`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceProxyVolumeTexture {
    pub instance_data_rt: HashMap<u64, FNDIVolumeTextureInstanceDataRenderThread>,
}

impl FNiagaraDataInterfaceProxyVolumeTexture {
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

/// Data Interface allowing GPU sampling of 3D volume textures matching `UNiagaraDataInterfaceVolumeTexture`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceVolumeTexture {
    pub texture: Option<FNiagaraVolumeTextureAsset>,
    pub texture_user_parameter: String,
    pub instance_data_gt: HashMap<u64, FNDIVolumeTextureInstanceDataGameThread>,
    pub proxy: FNiagaraDataInterfaceProxyVolumeTexture,
}

impl UNiagaraDataInterfaceVolumeTexture {
    /// Return true only for GPU compute simulation matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(target: ENiagaraSimTarget) -> bool {
        target == ENiagaraSimTarget::GPUComputeSim
    }

    /// Return true matching `HasPreSimulateTick`.
    pub fn has_pre_simulate_tick(&self) -> bool {
        true
    }

    /// Set the bound texture when `Some`, preserving existing texture on `None` matching `SetTexture`.
    pub fn set_texture(&mut self, texture: Option<FNiagaraVolumeTextureAsset>) {
        if let Some(tex) = texture {
            self.texture = Some(tex);
        }
    }

    /// Compare two volume texture DIs for equality matching `Equals`.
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
            FNDIVolumeTextureInstanceDataGameThread {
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

    /// Sync GT/RT texture binding when resolved texture changes matching `PerInstanceTick`.
    pub fn per_instance_tick(
        &mut self,
        system_instance_id: u64,
        user_param_override: Option<&FNiagaraVolumeTextureAsset>,
    ) -> bool {
        let resolved = user_param_override.or(self.texture.as_ref()).cloned();
        let Some(inst) = self.instance_data_gt.get_mut(&system_instance_id) else {
            return false;
        };
        let resolved_id = resolved.as_ref().map(|t| t.asset_id);
        if inst.current_texture_id != resolved_id
            && let Some(tex) = resolved
            && tex.is_supported_volume()
        {
            inst.current_texture_id = Some(tex.asset_id);
            inst.current_texture_size = tex.size;
            let rt = self
                .proxy
                .instance_data_rt
                .entry(system_instance_id)
                .or_default();
            rt.texture_reference_id = Some(tex.asset_id);
            rt.texture_dimension = Some(tex.dimension);
            rt.sampler_state = tex.sampler;
            rt.texture_size = [tex.size[0] as f32, tex.size[1] as f32, tex.size[2] as f32];
            rt.transient_rdg_texture_id = None;
        }
        false
    }

    /// Return mip-0 volume dimensions as floats matching `GetTextureDimensions`.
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

    /// CPU fallback for `SampleVolumeTexture` returning magenta `(1, 0, 1, 1)` matching UE 6.
    pub fn sample_volume_texture_cpu(&self, _uvw: [f32; 3], _mip_level: f32) -> [f32; 4] {
        [1.0, 0.0, 1.0, 1.0]
    }

    /// Populate GPU shader parameters and cache transient RDG handle matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        &mut self,
        system_instance_id: u64,
        ctx: &FNiagaraDISetShaderParametersContext,
        texture_param_offset: u16,
    ) -> FVolumeTextureShaderParameters {
        if let Some(inst) = self.proxy.instance_data_rt.get_mut(&system_instance_id)
            && let Some(tex_ref_id) = inst.texture_reference_id
        {
            let mut rdg_id = 0u64;
            let mut is_black = false;
            if ctx.is_resource_bound(texture_param_offset) {
                if inst.transient_rdg_texture_id.is_none()
                    && inst.texture_dimension == Some(ENiagaraTextureDimension::Texture3D)
                {
                    inst.transient_rdg_texture_id = Some(tex_ref_id);
                }
                if let Some(cached) = inst.transient_rdg_texture_id {
                    rdg_id = cached;
                } else {
                    is_black = true;
                }
            }
            FVolumeTextureShaderParameters {
                texture_size: inst.texture_size,
                texture_rdg_id: rdg_id,
                is_black_fallback: is_black,
                sampler: inst.sampler_state,
            }
        } else {
            FVolumeTextureShaderParameters {
                texture_size: [0.0, 0.0, 0.0],
                texture_rdg_id: 0,
                is_black_fallback: true,
                sampler: ENiagaraSamplerFilter::Point,
            }
        }
    }

    /// Return exposed GPU function signatures matching `GetFunctionsInternal`.
    pub fn get_functions_internal() -> Vec<FNiagaraDIFunctionSig> {
        vec![
            FNiagaraDIFunctionSig {
                name: LOAD_VOLUME_TEXTURE_NAME.to_string(),
                input_types: vec![
                    "VolumeTexture".into(),
                    "Int".into(),
                    "Int".into(),
                    "Int".into(),
                    "Int".into(),
                ],
                output_types: vec!["Vec4".into()],
            },
            FNiagaraDIFunctionSig {
                name: SAMPLE_VOLUME_TEXTURE_NAME.to_string(),
                input_types: vec!["VolumeTexture".into(), "Vec3".into(), "Float".into()],
                output_types: vec!["Vec4".into()],
            },
            FNiagaraDIFunctionSig {
                name: VOLUME_TEXTURE_DIMS_NAME.to_string(),
                input_types: vec!["VolumeTexture".into()],
                output_types: vec!["Vec3".into()],
            },
        ]
    }

    /// Check whether `function_name` is handled by the template HLSL matching `GetFunctionHLSL`.
    pub fn get_function_hlsl(function_name: &str) -> bool {
        matches!(
            function_name,
            LOAD_VOLUME_TEXTURE_NAME | SAMPLE_VOLUME_TEXTURE_NAME | VOLUME_TEXTURE_DIMS_NAME
        )
    }
}
