use crate::niagara_data_interface::{FNiagaraDIFunctionSig, FNiagaraDISetShaderParametersContext};
use crate::niagara_data_interface_volume_texture::ENiagaraSamplerFilter;

/// Template HLSL path matching `NiagaraDataInterfaceGBufferLocal::TemplateShaderFile`.
pub const GBUFFER_TEMPLATE_SHADER_FILE: &str =
    "/Plugin/FX/Niagara/Private/NiagaraDataInterfaceGBufferTemplate.ush";

/// GBuffer DI function version constants matching `EDIFunctionVersion`.
pub const GBUFFER_VERSION_INITIAL: u32 = 0;
pub const GBUFFER_VERSION_ADDED_APPLY_VIEWPORT_OFFSET: u32 = 1;
pub const GBUFFER_VERSION_LATEST: u32 = GBUFFER_VERSION_ADDED_APPLY_VIEWPORT_OFFSET;

/// Misc usage flag bit for partial depth collision queries matching `UsesPartialDepthCollisionQuery`.
pub const MISC_USAGE_USES_PARTIAL_DEPTH_COLLISION_QUERY: u16 = 1 << 0;

/// GBuffer attribute table entry matching `NiagaraDataInterfaceGBufferLocal::FGBufferAttribute`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FGBufferAttributeSpec {
    pub attribute_name: &'static str,
    pub hlsl_type: &'static str,
    pub niagara_type: &'static str,
    pub screen_uv_function_name: &'static str,
    pub misc_usage_bitmask: u16,
}

/// All 14 UE 6 GBuffer attributes matching `GetGBufferAttributes()`.
pub const GBUFFER_ATTRIBUTES: [FGBufferAttributeSpec; 14] = [
    FGBufferAttributeSpec {
        attribute_name: "DiffuseColor",
        hlsl_type: "float3",
        niagara_type: "Vec3",
        screen_uv_function_name: "DecodeDiffuseColor",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "WorldNormal",
        hlsl_type: "float3",
        niagara_type: "Vec3",
        screen_uv_function_name: "DecodeWorldNormal",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "ScreenVelocity",
        hlsl_type: "float3",
        niagara_type: "Vec3",
        screen_uv_function_name: "DecodeScreenVelocity",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "WorldVelocity",
        hlsl_type: "float3",
        niagara_type: "Vec3",
        screen_uv_function_name: "DecodeWorldVelocity",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "BaseColor",
        hlsl_type: "float3",
        niagara_type: "Vec3",
        screen_uv_function_name: "DecodeBaseColor",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "Metallic",
        hlsl_type: "float",
        niagara_type: "Float",
        screen_uv_function_name: "DecodeMetallic",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "Specular",
        hlsl_type: "float",
        niagara_type: "Float",
        screen_uv_function_name: "DecodeSpecular",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "Roughness",
        hlsl_type: "float",
        niagara_type: "Float",
        screen_uv_function_name: "DecodeRoughness",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "Depth",
        hlsl_type: "float",
        niagara_type: "Float",
        screen_uv_function_name: "DecodeDepth",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "PartialDepth",
        hlsl_type: "float",
        niagara_type: "Float",
        screen_uv_function_name: "DecodePartialDepth",
        misc_usage_bitmask: MISC_USAGE_USES_PARTIAL_DEPTH_COLLISION_QUERY,
    },
    FGBufferAttributeSpec {
        attribute_name: "CustomDepth",
        hlsl_type: "float",
        niagara_type: "Float",
        screen_uv_function_name: "DecodeCustomDepth",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "CustomStencil",
        hlsl_type: "int",
        niagara_type: "Int",
        screen_uv_function_name: "DecodeCustomStencil",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "SceneColor",
        hlsl_type: "float4",
        niagara_type: "Vec4",
        screen_uv_function_name: "DecodeSceneColor",
        misc_usage_bitmask: 0,
    },
    FGBufferAttributeSpec {
        attribute_name: "ShadingModelID",
        hlsl_type: "int",
        niagara_type: "Int",
        screen_uv_function_name: "DecodeShadingModelID",
        misc_usage_bitmask: 0,
    },
];

/// Versioned GBuffer DI function signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FGBufferFunctionSignature {
    pub sig: FNiagaraDIFunctionSig,
    pub function_version: u32,
    pub misc_usage_bitmask: u16,
    pub apply_viewport_offset_default: Option<bool>,
}

/// Shader parameters matching `NiagaraDataInterfaceGBufferLocal::FShaderParameters`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FGBufferShaderParameters {
    pub velocity_texture_id: Option<u64>,
    pub used_black_fallback: bool,
    pub sampler: ENiagaraSamplerFilter,
}

/// GPU GBuffer attribute sampling data interface matching UE `UNiagaraDataInterfaceGBuffer`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceGBuffer;

impl UNiagaraDataInterfaceGBuffer {
    /// Generate all 14 `Decode*` function signatures matching `GetFunctionsInternal`.
    pub fn get_functions_internal() -> Vec<FGBufferFunctionSignature> {
        GBUFFER_ATTRIBUTES
            .iter()
            .map(|attr| FGBufferFunctionSignature {
                sig: FNiagaraDIFunctionSig {
                    name: attr.screen_uv_function_name.to_string(),
                    input_types: vec!["GBuffer".into(), "Vec2".into(), "Bool".into()],
                    output_types: vec!["Bool".into(), attr.niagara_type.into()],
                },
                function_version: GBUFFER_VERSION_LATEST,
                misc_usage_bitmask: attr.misc_usage_bitmask,
                apply_viewport_offset_default: Some(true),
            })
            .collect()
    }

    /// Return true when `definition_name` matches any GBuffer `Decode*` function (`GetFunctionHLSL`).
    pub fn get_function_hlsl(definition_name: &str) -> bool {
        GBUFFER_ATTRIBUTES
            .iter()
            .any(|attr| attr.screen_uv_function_name == definition_name)
    }

    /// Upgrade pre-`AddedApplyViewportOffset` signatures by appending `ApplyViewportOffset = false`.
    pub fn upgrade_function_call(func: &mut FGBufferFunctionSignature) -> bool {
        if func.function_version == GBUFFER_VERSION_LATEST {
            return false;
        }
        let mut changed = false;
        if func.function_version < GBUFFER_VERSION_ADDED_APPLY_VIEWPORT_OFFSET {
            func.sig.input_types.push("Bool".to_string());
            func.apply_viewport_offset_default = Some(false);
            changed = true;
        }
        func.function_version = GBUFFER_VERSION_LATEST;
        changed
    }

    /// Populate velocity texture parameter with produced check and black fallback matching `SetShaderParameters`.
    pub fn set_shader_parameters(
        ctx: &FNiagaraDISetShaderParametersContext,
        velocity_texture_param_offset: u16,
        scene_velocity_texture: Option<(u64, bool)>,
        black_texture_id: u64,
    ) -> FGBufferShaderParameters {
        if !ctx.is_resource_bound(velocity_texture_param_offset) {
            return FGBufferShaderParameters {
                velocity_texture_id: None,
                used_black_fallback: false,
                sampler: ENiagaraSamplerFilter::Point,
            };
        }
        match scene_velocity_texture {
            Some((tex_id, true)) if tex_id != 0 => FGBufferShaderParameters {
                velocity_texture_id: Some(tex_id),
                used_black_fallback: false,
                sampler: ENiagaraSamplerFilter::Point,
            },
            _ => FGBufferShaderParameters {
                velocity_texture_id: Some(black_texture_id),
                used_black_fallback: true,
                sampler: ENiagaraSamplerFilter::Point,
            },
        }
    }
}
