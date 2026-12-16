use crate::compiled_data::ENiagaraSimTarget;
use crate::niagara_data_interface::{FNiagaraDIFunctionSig, FNiagaraDISetShaderParametersContext};
use crate::niagara_data_interface_volume_texture::{
    ENiagaraSamplerFilter, ENiagaraTextureDimension,
};
use hashbrown::HashMap;

/// Template HLSL include path matching `UNiagaraDataInterfaceCubeTexture::TemplateShaderFilePath`.
pub const CUBE_TEXTURE_TEMPLATE_SHADER_PATH: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceCubeTextureTemplate.ush";
/// Function name for cubemap sampling matching `SampleCubeTextureName`.
pub const SAMPLE_CUBE_TEXTURE_NAME: &str = "SampleCubeTexture";
/// Function name for cubemap mip-0 dimensions matching `TextureDimsName`.
pub const CUBE_TEXTURE_DIMS_NAME: &str = "TextureDimensions";

/// Supported texture kind bound to `UNiagaraDataInterfaceCubeTexture`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ECubeTextureKind {
    TextureCube,
    TextureRenderTargetCube,
    Other,
}

/// Cubemap texture descriptor bound to `UNiagaraDataInterfaceCubeTexture`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraCubeTextureAsset {
    pub asset_id: u64,
    pub kind: ECubeTextureKind,
    pub dimension: ENiagaraTextureDimension,
    pub size_x: i32,
    pub size_y: i32,
    pub sampler: ENiagaraSamplerFilter,
}

impl FNiagaraCubeTextureAsset {
    /// Check if this asset is a valid `UTextureCube` or `UTextureRenderTargetCube`.
    pub fn is_supported_cube(&self) -> bool {
        matches!(
            self.kind,
            ECubeTextureKind::TextureCube | ECubeTextureKind::TextureRenderTargetCube
        )
    }

    /// Return mip-0 cubemap face dimensions matching UE 6 (`(SizeX, SizeX)` for render target cubes).
    pub fn face_dimensions(&self) -> [i32; 2] {
        match self.kind {
            ECubeTextureKind::TextureCube => [self.size_x, self.size_y],
            ECubeTextureKind::TextureRenderTargetCube => [self.size_x, self.size_x],
            ECubeTextureKind::Other => [0, 0],
        }
    }
}

/// Game-thread per-instance state matching `FNDICubeTextureInstanceData_GameThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDICubeTextureInstanceDataGameThread {
    pub current_texture_id: Option<u64>,
    pub current_texture_size: [i32; 2],
    pub user_param_name: String,
}

/// Render-thread per-instance state matching `FNDICubeTextureInstanceData_RenderThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNDICubeTextureInstanceDataRenderThread {
    pub texture_reference_id: Option<u64>,
    pub texture_dimension: Option<ENiagaraTextureDimension>,
    pub sampler_state: ENiagaraSamplerFilter,
    pub texture_size: [i32; 2],
    pub transient_rdg_texture_id: Option<u64>,
}

/// Shader parameters matching `UNiagaraDataInterfaceCubeTexture::FShaderParameters`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FCubeTextureShaderParameters {
    pub texture_size: [i32; 2],
    pub texture_rdg_id: u64,
    pub is_black_fallback: bool,
    pub sampler: ENiagaraSamplerFilter,
}

/// Render-thread proxy matching `FNiagaraDataInterfaceProxyCubeTexture`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraDataInterfaceProxyCubeTexture {
    pub instance_data_rt: HashMap<u64, FNDICubeTextureInstanceDataRenderThread>,
}

impl FNiagaraDataInterfaceProxyCubeTexture {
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

/// Data Interface allowing GPU sampling of cubemap textures matching `UNiagaraDataInterfaceCubeTexture`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceCubeTexture {
    pub texture: Option<FNiagaraCubeTextureAsset>,
    pub texture_user_parameter: String,
    pub instance_data_gt: HashMap<u64, FNDICubeTextureInstanceDataGameThread>,
    pub proxy: FNiagaraDataInterfaceProxyCubeTexture,
}

impl UNiagaraDataInterfaceCubeTexture {
    /// Return true only for GPU compute simulation matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(target: ENiagaraSimTarget) -> bool {
        target == ENiagaraSimTarget::GPUComputeSim
    }

    /// Return true matching `HasPreSimulateTick`.
    pub fn has_pre_simulate_tick(&self) -> bool {
        true
    }

    /// Set the bound texture when `Some`, ignoring `None` matching `SetTexture`.
    pub fn set_texture(&mut self, texture: Option<FNiagaraCubeTextureAsset>) {
        if let Some(tex) = texture {
            self.texture = Some(tex);
        }
    }

    /// Compare two cube texture DIs matching `Equals`.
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
            FNDICubeTextureInstanceDataGameThread {
                current_texture_id: None,
                current_texture_size: [0, 0],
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

    /// Sync GT/RT cubemap binding when resolved texture changes matching `PerInstanceTick`.
    pub fn per_instance_tick(
        &mut self,
        system_instance_id: u64,
        user_param_override: Option<&FNiagaraCubeTextureAsset>,
    ) -> bool {
        let resolved = user_param_override.or(self.texture.as_ref()).cloned();
        let Some(inst) = self.instance_data_gt.get_mut(&system_instance_id) else {
            return false;
        };
        let resolved_id = resolved.as_ref().map(|t| t.asset_id);
        if inst.current_texture_id != resolved_id
            && let Some(tex) = resolved
            && tex.is_supported_cube()
        {
            let size = tex.face_dimensions();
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
            rt.texture_size = size;
            rt.transient_rdg_texture_id = None;
        }
        false
    }

    /// Return mip-0 integer `[width, height]` matching `GetTextureDimensions`.
    pub fn get_texture_dimensions(&self, system_instance_id: u64) -> [i32; 2] {
        self.instance_data_gt
            .get(&system_instance_id)
            .map_or([0, 0], |inst| inst.current_texture_size)
    }

    /// CPU fallback for `SampleCubeTexture` returning magenta `(1, 0, 1, 1)` matching UE 6.
    pub fn sample_cube_texture_cpu(&self, _uvw: [f32; 3], _mip_level: f32) -> [f32; 4] {
        [1.0, 0.0, 1.0, 1.0]
    }

    /// Populate GPU shader parameters and cache transient RDG handle matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        &mut self,
        system_instance_id: u64,
        ctx: &FNiagaraDISetShaderParametersContext,
        texture_param_offset: u16,
    ) -> FCubeTextureShaderParameters {
        if let Some(inst) = self.proxy.instance_data_rt.get_mut(&system_instance_id)
            && let Some(tex_ref_id) = inst.texture_reference_id
        {
            let mut rdg_id = 0u64;
            let mut is_black = false;
            if ctx.is_resource_bound(texture_param_offset) {
                if inst.transient_rdg_texture_id.is_none()
                    && inst.texture_dimension == Some(ENiagaraTextureDimension::TextureCube)
                {
                    inst.transient_rdg_texture_id = Some(tex_ref_id);
                }
                if let Some(cached) = inst.transient_rdg_texture_id {
                    rdg_id = cached;
                } else {
                    is_black = true;
                }
            }
            FCubeTextureShaderParameters {
                texture_size: inst.texture_size,
                texture_rdg_id: rdg_id,
                is_black_fallback: is_black,
                sampler: inst.sampler_state,
            }
        } else {
            FCubeTextureShaderParameters {
                texture_size: [0, 0],
                texture_rdg_id: 0,
                is_black_fallback: true,
                sampler: ENiagaraSamplerFilter::Point,
            }
        }
    }

    /// Return exposed function signatures matching `GetFunctionsInternal`.
    pub fn get_functions_internal() -> Vec<FNiagaraDIFunctionSig> {
        vec![
            FNiagaraDIFunctionSig {
                name: SAMPLE_CUBE_TEXTURE_NAME.to_string(),
                input_types: vec!["CubeTexture".into(), "Vec3".into(), "Float".into()],
                output_types: vec!["Vec4".into()],
            },
            FNiagaraDIFunctionSig {
                name: CUBE_TEXTURE_DIMS_NAME.to_string(),
                input_types: vec!["CubeTexture".into()],
                output_types: vec!["Int".into(), "Int".into()],
            },
        ]
    }

    /// Check whether `function_name` is handled by the template HLSL matching `GetFunctionHLSL`.
    pub fn get_function_hlsl(function_name: &str) -> bool {
        matches!(
            function_name,
            SAMPLE_CUBE_TEXTURE_NAME | CUBE_TEXTURE_DIMS_NAME
        )
    }
}
