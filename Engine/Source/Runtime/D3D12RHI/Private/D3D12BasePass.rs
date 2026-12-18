use super::render_target::FSceneTextures;
use super::simple::FSimpleElementBuffers;
use super::uniform_buffer::FD3D12UniformBuffer;
use super::vertex_buffer::{FGeometryUpload, FVertexStream};
use super::*;
use rhi::{EGBufferChannel, FRHIBasePass};

use std::sync::{Arc, Weak};

#[derive(Clone, Copy, Default)]
struct FMaterialBindings<'a> {
    scene_depth: Option<&'a ID3D12Resource>,
    sky_light: Option<&'a ID3D12Resource>,
    scene_color: Option<&'a ID3D12Resource>,
    custom_depth: Option<&'a ID3D12Resource>,
    custom_stencil: Option<&'a ID3D12Resource>,
    custom_target: bool,
}

impl<'a> FMaterialBindings<'a> {
    /// Convert optional resources into descriptor table entries matching MaterialShader slots.
    fn srvs(self) -> shader_resource_view::FMaterialSceneSRVs<'a> {
        shader_resource_view::FMaterialSceneSRVs {
            depth: self.scene_depth,
            sky_light: self.sky_light,
            scene_color: self.scene_color,
            custom_depth: self.custom_depth,
            custom_stencil: self.custom_stencil,
            primitive_id: None,
            receives_decals: None,
        }
    }
}

#[derive(Clone)]
struct FMaterialPipeline {
    scene_depth: Option<ID3D12Resource>,
    sky_light: Option<ID3D12Resource>,
    scene_color: Option<ID3D12Resource>,
    custom_depth: Option<ID3D12Resource>,
    custom_stencil: Option<ID3D12Resource>,
    custom_target: bool,
    uniforms: Option<FD3D12UniformBuffer>,
    raster_mode: Option<rhi::ERasterizerCullMode>,
    state: ID3D12PipelineState,
    root: ID3D12RootSignature,
    heap: Option<ID3D12DescriptorHeap>,
}

impl FMaterialPipeline {
    /// Borrow the bound scene resources when creating raster variants.
    fn bindings(&self) -> FMaterialBindings<'_> {
        FMaterialBindings {
            scene_depth: self.scene_depth.as_ref(),
            sky_light: self.sky_light.as_ref(),
            scene_color: self.scene_color.as_ref(),
            custom_depth: self.custom_depth.as_ref(),
            custom_stencil: self.custom_stencil.as_ref(),
            custom_target: self.custom_target,
        }
    }
}

pub(super) struct FBasePass {
    card_copy: Option<render_target::FCardCopyPipeline>,
    pub(super) editor: editor_primitives::FEditorPrimitives,
    root: ID3D12RootSignature,
    geometry: [[ID3D12PipelineState; 3]; 3],
    vertex_code: Vec<u8>,
    dynamic_pipelines: Vec<FDynamicPipeline>,
    decal_pipelines: Vec<FDecalCacheEntry>,
    post_process_pipelines: Vec<FPostProcessMaterialCacheEntry>,
    post_process_materials: Vec<FPreparedPostProcessMaterial>,
    post_process_target: Option<FPostProcessMaterialTarget>,
    permutations: Vec<(Weak<rhi::FRHIMaterialShader>, FMaterialPipeline)>,
    geometry_root: ID3D12RootSignature,
    materials: shader_resource_view::FMaterialViews,
    scalar: ID3D12PipelineState,
    resolve: ID3D12PipelineState,
    shared: Option<FSharedResources>,
    views: Vec<Option<FPassView>>,
    uploads: Vec<FGeometryUpload>,
}

struct FDynamicPipeline {
    vertex_code: Option<Weak<Vec<u8>>>,
    code: Weak<Vec<u8>>,
    scene_depth: bool,
    sky_light: bool,
    scene_color: bool,
    custom_depth: bool,
    custom_stencil: bool,
    custom_target: bool,
    attachment: usize,
    textures: usize,
    extra_uv: bool,
    extra_uv_regs: u8,
    vertex_color: bool,
    separate_color: bool,
    separate_extra_uv: bool,
    tangent_space: bool,
    raster_mode: Option<rhi::ERasterizerCullMode>,
    root: ID3D12RootSignature,
    state: ID3D12PipelineState,
}

impl FDynamicPipeline {
    /// Count 4-float extra UV attributes required on input slot 1 beyond the ExtraUV pair.
    fn extra_uv_regs(shader: &rhi::FRHIMaterialShader) -> u8 {
        u8::from(shader.extra_uv[2] != 0)
            + u8::from(shader.extra_uv[4] != 0)
            + u8::from(shader.extra_uv[6] != 0)
    }

    /// Separate immutable shader permutations from per-instance CBV and texture tables.
    fn matches(
        &self,
        shader: &rhi::FRHIMaterialShader,
        raster_mode: Option<rhi::ERasterizerCullMode>,
        custom_target: bool,
    ) -> bool {
        self.raster_mode == raster_mode
            && self.custom_target == custom_target
            && self.attachment == shader.attachment
            && self.extra_uv == (shader.extra_uv[0] != 0)
            && self.extra_uv_regs == Self::extra_uv_regs(shader)
            && self.vertex_color == shader.vertex_color
            && self.separate_color == shader.separate_color
            && self.separate_extra_uv == shader.separate_extra_uv
            && self.tangent_space == shader.tangent_space
            && self.scene_depth == shader.scene_depth
            && self.sky_light == shader.sky_light
            && self.scene_color == shader.scene_color
            && self.custom_depth == shader.custom_depth
            && self.custom_stencil == shader.custom_stencil
            && self.textures == shader.resources.len()
            && self.code.ptr_eq(&Arc::downgrade(&shader.code))
            && match (&self.vertex_code, &shader.vertex_code) {
                (Some(a), Some(b)) => a.ptr_eq(&Arc::downgrade(b)),
                (None, None) => true,
                _ => false,
            }
    }
}

struct FDecalCube {
    _vertex: ID3D12Resource,
    _index: ID3D12Resource,
    vbv: D3D12_VERTEX_BUFFER_VIEW,
    ibv: D3D12_INDEX_BUFFER_VIEW,
}

impl FDecalCube {
    /// Allocate static [-1,1]^3 cube vertex and index buffers for projected decals.
    fn new(rhi: &FD3D12DynamicRHI) -> Result<Self, String> {
        let mut vertices = [[0f32; 3]; 8];
        for (i, slot) in vertices.iter_mut().enumerate() {
            *slot = [
                if i & 4 != 0 { -1. } else { 1. },
                if i & 2 != 0 { -1. } else { 1. },
                if i & 1 != 0 { -1. } else { 1. },
            ];
        }
        const INDICES: [u32; 36] = [
            0, 2, 3, 0, 3, 1, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 6, 7, 2, 7, 3, 0, 4, 6, 0, 6,
            2, 1, 3, 7, 1, 7, 5,
        ];
        let v_bytes = bytemuck::cast_slice(&vertices);
        let i_bytes = bytemuck::cast_slice(&INDICES);
        let vertex = rhi
            .buffer(v_bytes.len(), D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate decal cube vertices: {e}"))?;
        let index = rhi
            .buffer(i_bytes.len(), D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate decal cube indices: {e}"))?;
        FD3D12DynamicRHI::upload_regions(&vertex, &[(0, v_bytes)])
            .map_err(|e| format!("Upload decal cube vertices: {e}"))?;
        FD3D12DynamicRHI::upload_regions(&index, &[(0, i_bytes)])
            .map_err(|e| format!("Upload decal cube indices: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: Both upload buffers stay retained on FSharedResources for all decal draws.
        let (vbv, ibv) = unsafe {
            (
                D3D12_VERTEX_BUFFER_VIEW {
                    BufferLocation: vertex.GetGPUVirtualAddress(),
                    SizeInBytes: v_bytes.len() as u32,
                    StrideInBytes: 12,
                },
                D3D12_INDEX_BUFFER_VIEW {
                    BufferLocation: index.GetGPUVirtualAddress(),
                    SizeInBytes: i_bytes.len() as u32,
                    Format: DXGI_FORMAT_R32_UINT,
                },
            )
        };
        Ok(Self {
            _vertex: vertex,
            _index: index,
            vbv,
            ibv,
        })
    }
}

#[derive(Clone)]
struct FDecalPipeline {
    root: ID3D12RootSignature,
    state: ID3D12PipelineState,
    heap: Option<ID3D12DescriptorHeap>,
    uniforms: Option<FD3D12UniformBuffer>,
}

struct FPreparedDecal {
    constants: [u32; 32],
    pipeline: FDecalPipeline,
}

struct FDecalCacheEntry {
    vertex_code: Weak<Vec<u8>>,
    code: Weak<Vec<u8>>,
    textures: usize,
    dynamic: bool,
    outputs: [bool; 4],
    modulate: bool,
    alpha_composite: bool,
    cull_front: bool,
    scene_depth: bool,
    sky_light: bool,
    scene_color: bool,
    custom_depth: bool,
    custom_stencil: bool,
    root: ID3D12RootSignature,
    state: ID3D12PipelineState,
}

impl FDecalCacheEntry {
    /// Match immutable decal shader code, blend mode, raster cull, and SRV table layout.
    fn matches(&self, shader: &rhi::FRHIMaterialShader, cull_front: bool) -> bool {
        self.outputs == shader.decal_outputs
            && self.modulate == shader.decal_modulate
            && self.alpha_composite == shader.decal_alpha_composite
            && self.cull_front == cull_front
            && self.textures == shader.resources.len()
            && self.dynamic == !shader.uniforms.is_empty()
            && self.sky_light == shader.sky_light
            && self.scene_color == shader.scene_color
            && self.custom_depth == shader.custom_depth
            && self.custom_stencil == shader.custom_stencil
            && self.scene_depth
            && self.code.ptr_eq(&Arc::downgrade(&shader.code))
            && shader
                .vertex_code
                .as_ref()
                .is_some_and(|v| self.vertex_code.ptr_eq(&Arc::downgrade(v)))
    }
}

/// Cache compiled MD_PostProcess graphics pipelines by shader objects and scene SRV flags.
struct FPostProcessMaterialCacheEntry {
    vertex_code: Weak<Vec<u8>>,
    code: Weak<Vec<u8>>,
    textures: usize,
    dynamic: bool,
    scene_depth: bool,
    sky_light: bool,
    scene_color: bool,
    custom_depth: bool,
    custom_stencil: bool,
    root: ID3D12RootSignature,
    state: ID3D12PipelineState,
}

impl FPostProcessMaterialCacheEntry {
    /// Match immutable MD_PostProcess shader and SRV layout properties.
    fn matches(&self, shader: &rhi::FRHIMaterialShader) -> bool {
        let Some(vs) = &shader.vertex_code else {
            return false;
        };
        self.vertex_code.as_ptr() == Arc::as_ptr(vs)
            && self.code.as_ptr() == Arc::as_ptr(&shader.code)
            && self.textures == shader.resources.len()
            && self.dynamic == !shader.uniforms.is_empty()
            && self.scene_depth == shader.scene_depth
            && self.sky_light == shader.sky_light
            && self.scene_color == shader.scene_color
            && self.custom_depth == shader.custom_depth
            && self.custom_stencil == shader.custom_stencil
    }
}

/// Prepared BeforeTonemapping post-process material draw with bound SRVs and uniforms.
struct FPreparedPostProcessMaterial {
    weight: f32,
    need_depth: bool,
    need_scene_color: bool,
    root: ID3D12RootSignature,
    state: ID3D12PipelineState,
    heap: Option<ID3D12DescriptorHeap>,
    uniforms: Option<FD3D12UniformBuffer>,
}

/// Reusable HDR RGBA16F scratch render target and views for MD_PostProcess passes.
struct FPostProcessMaterialTarget {
    extent: [u32; 2],
    texture: ID3D12Resource,
    rtv: ID3D12DescriptorHeap,
    srv: ID3D12DescriptorHeap,
}

impl FPostProcessMaterialTarget {
    /// Allocate or resize the RGBA16F scratch target, RTV heap, and SRV heap to match the view.
    fn prepare(
        current: &mut Option<Self>,
        device: &ID3D12Device,
        extent: [u32; 2],
    ) -> Result<(), String> {
        if current.as_ref().is_some_and(|t| t.extent == extent) {
            return Ok(());
        }
        let heap_props = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(extent[0].max(1)),
            Height: extent[1].max(1),
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let mut texture = None;
        #[allow(unsafe_code)]
        // SAFETY: Valid D3D12 descriptors remain live during synchronous committed resource creation.
        unsafe {
            device.CreateCommittedResource(
                &heap_props,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                None,
                &mut texture,
            )
        }
        .map_err(|e| format!("Allocate post-process material RT: {e}"))?;
        let texture = texture.ok_or("Null post-process material RT")?;
        let (rtv, srv) = Self::create_views(device, &texture)?;
        *current = Some(Self {
            extent,
            texture,
            rtv,
            srv,
        });
        Ok(())
    }

    /// Create dedicated single-slot RTV and shader-visible SRV heaps for the scratch target.
    fn create_views(
        device: &ID3D12Device,
        texture: &ID3D12Resource,
    ) -> Result<(ID3D12DescriptorHeap, ID3D12DescriptorHeap), String> {
        let rtv_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            NumDescriptors: 1,
            ..Default::default()
        };
        let srv_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 1,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: Newly allocated heaps bind the committed RT resource before returning.
        unsafe {
            let rtv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&rtv_desc)
                .map_err(|e| format!("Create PP material RTV heap: {e}"))?;
            let srv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&srv_desc)
                .map_err(|e| format!("Create PP material SRV heap: {e}"))?;
            device.CreateRenderTargetView(texture, None, rtv.GetCPUDescriptorHandleForHeapStart());
            device.CreateShaderResourceView(
                texture,
                None,
                srv.GetCPUDescriptorHandleForHeapStart(),
            );
            Ok((rtv, srv))
        }
    }
}

/// Build the fullscreen RGBA16F graphics pipeline state for one MD_PostProcess shader.
fn create_post_process_pso(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    shader: &rhi::FRHIMaterialShader,
) -> Result<ID3D12PipelineState, String> {
    let vs = shader
        .vertex_code
        .as_deref()
        .ok_or("Missing post-process VS")?;
    FD3D12DynamicRHI::graphics_pipeline(device, root, vs, &shader.code, |desc| {
        desc.RTVFormats[0] = DXGI_FORMAT_R16G16B16A16_FLOAT;
        desc.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
        desc.DepthStencilState.DepthEnable = FALSE;
        desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
    })
}

/// Convert IEEE float32 scalar to binary16 bits for DecalParameters color packing.
fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let abs = bits & 0x7fff_ffff;
    if abs >= 0x7f80_0000 {
        return sign | 0x7c00 | u16::from(abs > 0x7f80_0000);
    }
    let exp = ((abs >> 23) as i32) - 127 + 15;
    let mant = abs & 0x007f_ffff;
    if exp >= 31 {
        return sign | 0x7bff;
    }
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let m = (mant | 0x0080_0000) >> (14 - exp);
        return sign | m as u16;
    }
    sign | ((exp as u16) << 10) | ((mant >> 13) as u16)
}

/// Pack 32 DWORDs of DecalParameters (DecalToClip, TranslatedWorldToDecal, Color, Fade).
fn pack_decal_constants(draw: &rhi::FRHIDecalDraw) -> [u32; 32] {
    let mut out = [0u32; 32];
    for (dst, &val) in out[..16].iter_mut().zip(draw.matrix.as_flattened()) {
        *dst = val.to_bits();
    }
    for (dst, &val) in out[16..28]
        .iter_mut()
        .zip(draw.world_to_decal.as_flattened())
    {
        *dst = val.to_bits();
    }
    let [r, g, b, a] = draw.color.map(f32_to_f16);
    out[28] = u32::from(r) | (u32::from(g) << 16);
    out[29] = u32::from(b) | (u32::from(a) << 16);
    out[30] = draw.lifetime_opacity.to_bits();
    out[31] = draw.screen_size_fade.to_bits();
    out
}

/// Create the D3D12 root signature shared by projected decal VS and PS (b2 + SRVs + b0 + b1).
fn create_decal_signature(
    device: &ID3D12Device,
    dynamic: bool,
    srv_count: u32,
) -> Result<ID3D12RootSignature, String> {
    let range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: srv_count.max(1),
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let mut params = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    ShaderRegister: 2,
                    RegisterSpace: 0,
                    Num32BitValues: 32,
                },
            },
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &range,
                },
            },
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                    Num32BitValues: 26,
                },
            },
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_CBV,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR {
                    ShaderRegister: 1,
                    RegisterSpace: 0,
                },
            },
        },
    ];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_WRAP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_WRAP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_WRAP,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
        MaxLOD: f32::MAX,
        ShaderRegister: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        ..Default::default()
    };
    let count = if dynamic { 4 } else { 3 };
    let desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: count,
        pParameters: params.as_mut_ptr(),
        NumStaticSamplers: 1,
        pStaticSamplers: &sampler,
        Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT,
    };
    let mut blob = None;
    #[allow(unsafe_code)]
    // SAFETY: All descriptor ranges, parameters, and static samplers outlive serialization.
    unsafe { D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None) }
        .map_err(|e| format!("Serialize decal root signature: {e}"))?;
    let blob = blob.ok_or("Missing decal root signature blob")?;
    #[allow(unsafe_code)]
    // SAFETY: Owned ID3DBlob slice backs synchronous D3D12 CreateRootSignature.
    unsafe {
        let bytes =
            std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        device.CreateRootSignature(0, bytes)
    }
    .map_err(|e| format!("Create decal root signature: {e}"))
}

/// Configure independent MRT blend state matching UE BeforeLighting decal blend modes.
fn decal_rt_blend(
    src: D3D12_BLEND,
    dst: D3D12_BLEND,
    enabled: bool,
) -> D3D12_RENDER_TARGET_BLEND_DESC {
    if !enabled {
        return D3D12_RENDER_TARGET_BLEND_DESC::default();
    }
    D3D12_RENDER_TARGET_BLEND_DESC {
        BlendEnable: TRUE,
        SrcBlend: src,
        DestBlend: dst,
        BlendOp: D3D12_BLEND_OP_ADD,
        SrcBlendAlpha: D3D12_BLEND_ZERO,
        DestBlendAlpha: D3D12_BLEND_ONE,
        BlendOpAlpha: D3D12_BLEND_OP_ADD,
        LogicOp: D3D12_LOGIC_OP_NOOP,
        RenderTargetWriteMask: 7,
        ..Default::default()
    }
}

/// Build the projected decal PSO with LESS_EQUAL reversed-Z depth test and back-face culling.
fn create_decal_pso(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    shader: &rhi::FRHIMaterialShader,
    cull_front: bool,
) -> Result<ID3D12PipelineState, String> {
    let vs = shader.vertex_code.as_deref().ok_or("Missing decal VS")?;
    let input_layout = [D3D12_INPUT_ELEMENT_DESC {
        SemanticName: windows::core::s!("POSITION"),
        SemanticIndex: 0,
        Format: DXGI_FORMAT_R32G32B32_FLOAT,
        InputSlot: 0,
        AlignedByteOffset: 0,
        InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
        InstanceDataStepRate: 0,
    }];
    FD3D12DynamicRHI::graphics_pipeline(device, root, vs, &shader.code, |desc| {
        desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
            pInputElementDescs: input_layout.as_ptr(),
            NumElements: input_layout.len() as u32,
        };
        desc.RasterizerState.FrontCounterClockwise = TRUE;
        desc.RasterizerState.CullMode = if cull_front {
            D3D12_CULL_MODE_FRONT
        } else {
            D3D12_CULL_MODE_BACK
        };
        desc.DepthStencilState = D3D12_DEPTH_STENCIL_DESC {
            DepthEnable: TRUE,
            DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ZERO,
            DepthFunc: D3D12_COMPARISON_FUNC_LESS_EQUAL,
            ..Default::default()
        };
        desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
        desc.NumRenderTargets = 4;
        desc.RTVFormats[0] = DXGI_FORMAT_R16G16B16A16_FLOAT;
        desc.RTVFormats[1] = DXGI_FORMAT_R10G10B10A2_UNORM;
        desc.RTVFormats[2] = DXGI_FORMAT_R8G8B8A8_UNORM;
        desc.RTVFormats[3] = DXGI_FORMAT_R8G8B8A8_UNORM_SRGB;
        desc.BlendState.IndependentBlendEnable = TRUE;
        let out = shader.decal_outputs;
        let ac = shader.decal_alpha_composite;
        desc.BlendState.RenderTarget[0] = decal_rt_blend(
            if ac {
                D3D12_BLEND_ONE
            } else {
                D3D12_BLEND_SRC_ALPHA
            },
            if ac {
                D3D12_BLEND_INV_SRC_ALPHA
            } else {
                D3D12_BLEND_ONE
            },
            out[0],
        );
        desc.BlendState.RenderTarget[1] =
            decal_rt_blend(D3D12_BLEND_SRC_ALPHA, D3D12_BLEND_INV_SRC_ALPHA, out[1]);
        desc.BlendState.RenderTarget[2] = decal_rt_blend(
            if ac {
                D3D12_BLEND_ONE
            } else {
                D3D12_BLEND_SRC_ALPHA
            },
            D3D12_BLEND_INV_SRC_ALPHA,
            out[2],
        );
        let src3 = if shader.decal_modulate {
            D3D12_BLEND_DEST_COLOR
        } else if ac {
            D3D12_BLEND_ONE
        } else {
            D3D12_BLEND_SRC_ALPHA
        };
        desc.BlendState.RenderTarget[3] = decal_rt_blend(src3, D3D12_BLEND_INV_SRC_ALPHA, out[3]);
    })
}
struct FSharedResources {
    _white: FD3D12Texture,
    srv: ID3D12DescriptorHeap,
    quad: FSimpleElementBuffers,
    decal_cube: FDecalCube,
}

/// An indexed draw carries a state change only at a winding boundary.
struct FIndexedDraw {
    indices: std::ops::Range<u32>,
    cull_mode: rhi::ERasterizerCullMode,
    transition: Option<ID3D12PipelineState>,
    facing: rhi::ECardMaterialFacing,
}

struct FSection {
    vertex_bounds: Option<([f32; 3], f32)>,
    card: [Option<Box<FMaterialPipeline>>; 3],
    nanite: bool,
    opaque: bool,
    spans: Vec<FIndexedDraw>,
    first_mode: rhi::ERasterizerCullMode,
    pipeline: Option<FMaterialPipeline>,
    selection: Option<FMaterialPipeline>,
    custom_depth: Option<(u8, [Option<Box<FMaterialPipeline>>; 3])>,
    shadow: [Option<Box<FMaterialPipeline>>; 3],
    first: u32,
    count: u32,
    textures: [Option<std::sync::Arc<shader_resource_view::FD3D12ShaderResourceView>>; 2],
}

impl FSection {
    /// Pack camera pose and object bounds into Transform[1] for GPU view-dependent WPO shaders.
    fn wpo_constants(&self, view: &FPassView) -> Option<[[f32; 4]; 4]> {
        let (center, radius) = self.vertex_bounds?;
        let [cx, cy, cz] = view.wpo_camera;
        let [r, u, f] = view.view_axes;
        Some([
            [cx, cy, cz, radius],
            [r[0], r[1], r[2], center[0]],
            [u[0], u[1], u[2], center[1]],
            [f[0], f[1], f[2], center[2]],
        ])
    }

    /// Track determinant changes even when mirrored surfaces use the same two-sided PSO.
    fn facing(&self) -> rhi::ECardMaterialFacing {
        self.spans
            .first()
            .map_or(rhi::ECardMaterialFacing::Single, |span| span.facing)
    }

    /// Only merge draws whose entire index ranges survived culling.
    fn complete(&self) -> bool {
        matches!(self.spans.as_slice(),[span] if span.indices.start==self.first&&span.indices.len()==self.count as usize)
    }

    /// Keep selection depth independent of the main material's rasterizer state.
    fn draw(&self, list: &ID3D12GraphicsCommandList, selection: bool) {
        let mut facing = self.facing();
        for span in &self.spans {
            if !selection && span.facing != facing {
                facing = span.facing;
                #[allow(unsafe_code)]
                // SAFETY: The material view signature reserves word 25 for the primitive sign.
                unsafe {
                    list.SetGraphicsRoot32BitConstant(2, facing.determinant().to_bits(), 25);
                }
            }
            if !selection && let Some(state) = &span.transition {
                #[allow(unsafe_code)]
                // SAFETY: These permutations use the same shader, resource layout and render targets.
                unsafe {
                    list.SetPipelineState(state);
                }
            }
            let range = &span.indices;
            #[allow(unsafe_code)]
            // SAFETY: Preparation checked each triangle range against the bound index view.
            unsafe {
                list.DrawIndexedInstanced(range.end - range.start, 1, range.start, 0, 0);
            }
        }
    }
}

struct FCardPass {
    new_physical_atlas: bool,
    clear: bool,
    tables: [[usize; 2]; 5],
    lighting: [[usize; 2]; 10],
    direct_lights: [usize; 2],
    direct_light_slots: Vec<u32>,
    radiosity: rhi::FRHIRadiosityParameters,
    diffuse_color_boost: f32,
    physical: render_target::FSurfaceCacheAtlas,
    copy: render_target::FCardCopyBindings,
    atlas: render_target::FCardCaptureAtlas,
    cameras: uniform_buffer::FD3D12CardViewBuffer,
    pages: Vec<rhi::FRHICardPage>,
}

impl FCardPass {
    /// Retain capture targets across frames while refreshing camera constants as needed.
    fn prepare(
        rhi: &FD3D12DynamicRHI,
        source: &rhi::FRHICardCapture,
        previous: Option<Self>,
    ) -> Result<Option<Self>, String> {
        let mut radiosity = source.radiosity;
        radiosity.capture_hit_distance = rhi.sample_histories || rhi.dump_path.is_some();
        let tables = [
            source.card_data,
            source.mesh_data,
            source.page_table,
            source.instance_map,
            source.primitive_map,
        ];
        if source.pages.is_empty() {
            if source.reset || source.page_table[1] == 0 {
                return Ok(None);
            }
            let Some(mut cache) = previous else {
                return Ok(None);
            };
            cache.pages.clear();
            cache.clear = false;
            cache.new_physical_atlas = false;
            cache.tables = tables;
            cache.lighting = source.lighting;
            cache.radiosity = radiosity;
            cache
                .physical
                .register_radiosity(&rhi.device, radiosity)
                .map_err(|e| format!("Reconfigure retained probe resources: {e}"))?;
            cache.direct_lights = source.direct_lights;
            cache
                .direct_light_slots
                .clone_from(&source.direct_light_slots);
            cache.diffuse_color_boost = source.diffuse_color_boost;
            return Ok(Some(cache));
        }
        let (old_capture, retained) = match previous {
            Some(old) => (Some(old.atlas), Some(old.physical)),
            None => (None, None),
        };
        let atlas = match old_capture {
            Some(atlas) if atlas.size == source.size && atlas.requested == source.compression => {
                atlas
            }
            _ => {
                render_target::FCardCaptureAtlas::new(&rhi.device, source.size, source.compression)
                    .map_err(|e| format!("Prepare capture atlas: {e}"))?
            }
        };
        for page in &source.pages {
            if page.transform.as_flattened().iter().any(|v| !v.is_finite()) {
                return Err(format!("Non-finite transform for card {}", page.card_index));
            }
        }
        let cameras = uniform_buffer::FD3D12CardViewBuffer::card_views(rhi, &source.pages)
            .map_err(|e| format!("Bind capture views: {e}"))?;
        let source_compression = atlas.compression;
        let (physical, clear, new_physical_atlas) = match retained {
            Some(mut atlas)
                if atlas.size == source.atlas_size && atlas.compression == source_compression =>
            {
                atlas
                    .register_radiosity(&rhi.device, radiosity)
                    .map_err(|e| format!("Register capture probe resources: {e}"))?;
                (atlas, source.reset, false)
            }
            _ => (
                render_target::FSurfaceCacheAtlas::new(
                    &rhi.device,
                    source.atlas_size,
                    radiosity,
                    source_compression,
                )
                .map_err(|e| format!("Prepare physical card atlas: {e}"))?,
                true,
                true,
            ),
        };
        let copy = render_target::FCardCopyBindings::new(rhi, source, &atlas, &physical, clear)
            .map_err(|e| format!("Prepare card copies: {e}"))?;
        Ok(Some(Self {
            tables,
            lighting: source.lighting,
            direct_lights: source.direct_lights,
            direct_light_slots: source.direct_light_slots.clone(),
            radiosity,
            diffuse_color_boost: source.diffuse_color_boost,
            new_physical_atlas,
            clear,
            atlas,
            cameras,
            pages: source.pages.clone(),
            physical,
            copy,
        }))
    }

    /// Submit the full mesh section under the page's material and reverse-Z projection.
    fn draw(
        &self,
        list: &ID3D12GraphicsCommandList,
        view: &FPassView,
        white: &ID3D12DescriptorHeap,
        index: usize,
    ) -> Result<(), String> {
        let page = &self.pages[index];
        self.atlas
            .viewport(list, page.rect)
            .map_err(|e| format!("Set card page {} bounds: {e}", page.page_index))?;
        for draw in &page.sections {
            let section_index = draw.section;
            let section = view
                .sections
                .get(section_index)
                .ok_or_else(|| format!("Invalid card section {section_index}"))?;
            if draw.first < section.first
                || draw.count == 0
                || !draw.count.is_multiple_of(3)
                || !draw.first.is_multiple_of(3)
                || draw
                    .first
                    .checked_add(draw.count)
                    .is_none_or(|v| v > section.first + section.count)
            {
                return Err(format!(
                    "Card draw {draw:?} exceeds section {section_index}"
                ));
            }
            let pso = section.card[draw.cull_mode as usize]
                .as_deref()
                .ok_or_else(|| format!("No {:?} card PSO for {section_index}", draw.cull_mode))?;
            view.bind_section(list, section_index);
            let heap = pso.heap.as_ref().unwrap_or(white);
            #[allow(unsafe_code)]
            // SAFETY: The signature belongs to the card PSO and the page retains both matrix payloads.
            unsafe {
                list.SetGraphicsRootSignature(&pso.root);
                list.SetPipelineState(&pso.state);
                for offset in [0, 16] {
                    list.SetGraphicsRoot32BitConstants(
                        0,
                        16,
                        page.transform.as_ptr().cast(),
                        offset,
                    );
                }
            }
            self.cameras
                .bind_card(list, index, draw.facing())
                .map_err(|e| format!("Bind page camera {index}: {e}"))?;
            if let Some(constants) = &pso.uniforms {
                constants.bind(list);
            }
            #[allow(unsafe_code)]
            // SAFETY: The section range was checked against the full stream during pass preparation.
            unsafe {
                list.SetDescriptorHeaps(&[Some(heap.clone())]);
                list.SetGraphicsRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
                list.DrawIndexedInstanced(draw.count, 1, draw.first, 0, 0);
            }
        }
        Ok(())
    }

    /// Rasterize the capture pages before the main view restores its own targets.
    fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        view: &FPassView,
        white: &ID3D12DescriptorHeap,
        dump: &mut dump_gpu::FDump,
        pipeline: &render_target::FCardCopyPipeline,
    ) -> Result<(), String> {
        if !self.clear {
            self.physical.clear_new_probes(list);
        }
        dump.card_tables(self.tables, self.lighting, self.direct_lights);
        if self.pages.is_empty() {
            dump.begin("LumenScene/RetainSurfaceCache", &["Lumen.PageTable"]);
            dump.end();
            return self
                .physical
                .dump(dump, pipeline)
                .map_err(|e| format!("Dump retained Lumen surface: {e}"));
        }
        self.copy
            .dump_upload(dump)
            .map_err(|e| format!("Export card history inputs: {e}"))?;
        self.atlas.begin(list);
        self.physical
            .resample_materials(list, pipeline, &self.atlas, &self.copy, dump)
            .map_err(|e| format!("Reproject physical material pages: {e}"))?;
        dump.begin(
            "LumenScene/RenderCardCapture",
            &[
                "Scene",
                "Lumen.Cards",
                "Lumen.MeshCards",
                "Lumen.PageBuffer",
            ],
        );
        for index in 0..self.pages.len() {
            if !self.clear && self.pages[index].copy_card_index.is_some() {
                continue;
            }
            self.draw(list, view, white, index)
                .map_err(|e| format!("Draw surface cache page {index}: {e}"))?;
        }
        dump.end();
        self.atlas
            .dump(dump)
            .map_err(|e| format!("Capture surface atlas outputs: {e}"))?;
        self.physical
            .resample_history(list, pipeline, &self.atlas, &self.copy, dump)
            .map_err(|e| format!("Resample previous card lighting: {e}"))?;
        dump.begin(
            "LumenScene/CopyCapturedCardPages",
            &[
                "Lumen.CardCaptureAlbedoAtlas",
                "Lumen.CardCaptureNormalAtlas",
                "Lumen.CardCaptureEmissiveAtlas",
                "Lumen.CardCaptureDepthStencilAtlas",
            ],
        );
        self.physical
            .copy(list, pipeline, &self.atlas, &self.copy, self.clear);
        dump.end();
        self.physical
            .compress_materials(
                list,
                pipeline,
                &self.atlas,
                &self.copy,
                dump,
                self.new_physical_atlas,
            )
            .map_err(|e| format!("Encode Lumen card materials: {e}"))?;
        self.physical
            .publish_history(list, pipeline, &self.atlas, &self.copy, dump)
            .map_err(|e| format!("Restore card lighting: {e}"))?;
        self.physical
            .dump(dump, pipeline)
            .map_err(|e| format!("Capture physical surface layers: {e}"))
    }
}

struct FPassView {
    wpo_camera: [f32; 3],
    view_axes: [[f32; 3]; 3],
    card_capture: Option<FCardPass>,
    shadows: rhi::FRHIShadowAtlas,
    cached_shadows: Vec<bool>,
    shadow_valid: bool,
    shadow_materials: Vec<Option<Weak<rhi::FRHIMaterialShader>>>,
    camera: [f32; 25],
    textures: FSceneTextures,
    stream: std::sync::Arc<FVertexStream>,
    dynamic: Option<(usize, Arc<FVertexStream>)>,
    sections: Vec<FSection>,
    translucent: Vec<(usize, f32)>,
    modulation: Vec<usize>,
    decals: Vec<FPreparedDecal>,
    _receives_decals_mask: Option<ID3D12Resource>,
    rect: [u32; 4],
    channel: EGBufferChannel,
    transform: [[f32; 4]; 4],
}

impl FPassView {
    /// Select the matching index buffer for opaque, shadow, selection and sorted draws.
    fn bind_section(&self, list: &ID3D12GraphicsCommandList, index: usize) {
        if let Some((split, stream)) = &self.dynamic
            && index >= *split
        {
            stream.bind(list)
        } else {
            self.stream.bind(list)
        }
    }
    /// Return the first draw using a different index space.
    fn boundary(&self) -> usize {
        self.dynamic
            .as_ref()
            .map_or(self.sections.len(), |(first, _)| *first)
    }

    /// Test only materials participating in this face, so other lights can retain their depths.
    fn matches_shadow(
        &self,
        index: usize,
        face: &rhi::FRHIProjectedShadow,
        materials: &[Option<Weak<rhi::FRHIMaterialShader>>],
    ) -> bool {
        if self.shadows.projections.get(index) != Some(face) {
            return false;
        }
        face.draws.iter().all(|draw| {
            let current = materials.get(draw.section).and_then(Option::as_ref);
            let old = self
                .shadow_materials
                .get(draw.section)
                .and_then(Option::as_ref);
            current.zip(old).is_some_and(|(a, b)| a.ptr_eq(b))
        })
    }
}

impl FBasePass {
    /// Schedule the initial copy once even when multiple panes share the same stream.
    pub(super) fn upload_geometry(&self, list: &ID3D12GraphicsCommandList) {
        for pending in &self.uploads {
            pending.record(list);
        }
    }

    /// Measure cold geometry traffic separately from the scene parameter uploads.
    pub(super) fn upload_bytes(&self) -> usize {
        self.uploads.iter().map(FGeometryUpload::bytes).sum()
    }

    /// Drop temporary staging allocations after successful presentation.
    pub(super) fn complete(&mut self) {
        self.uploads.clear();
        if let Some(Some(view)) = self.views.first_mut() {
            view.shadow_valid = true;
        }
    }

    /// Route each material interpolant through the native color mask shader and shared depth.
    pub(super) fn new(
        device: &ID3D12Device,
        vs: &[u8],
        ps: &[u8],
        hit: &[u8],
        copies: Option<&render_core::shader::FCardCaptureShaders>,
        screen: Option<&render_core::shader::FFXAAShaderMap>,
    ) -> Result<Self, String> {
        let root = FSimpleElementBuffers::signature(device, true)
            .map_err(|e| format!("GBuffer signature: {e}"))?;
        let geometry_root = FSimpleElementBuffers::sampled_signature(device, true, true)
            .map_err(|e| format!("GBuffer wrap sampler: {e}"))?;
        let make = |index: usize, format: DXGI_FORMAT, mode: Option<rhi::ERasterizerCullMode>| {
            let mut layout = FSimpleElementBuffers::layout();
            if index < 3 {
                layout[1].AlignedByteOffset = 0;
                layout[2].AlignedByteOffset = if index == 2 { 72 } else { 64 };
                layout[3].Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
                layout[3].AlignedByteOffset = (index as u32 + 1) * 16;
                layout[4].AlignedByteOffset = 0;
            }
            FD3D12DynamicRHI::graphics_pipeline(
                device,
                if index < 3 { &geometry_root } else { &root },
                vs,
                ps,
                |desc| {
                    desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
                        pInputElementDescs: layout.as_ptr(),
                        NumElements: layout.len() as u32,
                    };
                    if let Some(mode) = mode {
                        Self::set_cull_mode(desc, mode);
                    }
                    desc.RTVFormats[0] = format;
                    if index < 3 {
                        desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
                        desc.DepthStencilState.DepthEnable = TRUE;
                        desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
                        desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_GREATER_EQUAL;
                    }
                },
            )
        };
        let variants = |index: usize| -> Result<_, String> {
            let [both, cw, ccw] = rhi::ERasterizerCullMode::ALL.map(|mode| {
                make(index, FSceneTextures::FORMATS[index], Some(mode))
                    .map_err(|e| format!("GBuffer target {index} {mode:?}: {e}"))
            });
            Ok([both?, cw?, ccw?])
        };
        let geometry = [
            variants(0).map_err(|e| format!("GBufferA PSO: {e}"))?,
            variants(1).map_err(|e| format!("GBufferB PSO: {e}"))?,
            variants(2).map_err(|e| format!("GBufferC PSO: {e}"))?,
        ];
        let scalar = make(3, FSceneTextures::FORMATS[3], None);
        let resolve = make(4, DXGI_FORMAT_R16G16B16A16_FLOAT, None)
            .map_err(|e| format!("GBuffer resolve PSO: {e}"))?;
        let scalar = scalar.map_err(|e| format!("GBuffer scalar PSO: {e}"))?;
        Ok(Self {
            root,
            geometry,
            geometry_root,
            card_copy: copies
                .map(|code| render_target::FCardCopyPipeline::new(device, code))
                .transpose()
                .map_err(|e| format!("Create card copy passes: {e}"))?,
            editor: editor_primitives::FEditorPrimitives::new(device, vs, hit, screen)
                .map_err(|e| format!("Editor overlay: {e}"))?,
            vertex_code: vs.to_vec(),
            dynamic_pipelines: Vec::new(),
            decal_pipelines: Vec::new(),
            post_process_pipelines: Vec::new(),
            post_process_materials: Vec::new(),
            post_process_target: None,
            permutations: Vec::new(),
            materials: Default::default(),
            scalar,
            resolve,
            shared: None,
            views: Vec::new(),
            uploads: Vec::new(),
        })
    }

    /// Reuse geometry across channel changes and recreate surfaces only on a resize.
    pub(super) fn prepare(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        primary: Option<&FRHIBasePass>,
        additional: &[rhi::FRHIView],
        output_size: Option<[u32; 2]>,
        editor_samples: u32,
        scene_color: Option<ID3D12Resource>,
    ) -> Result<(), String> {
        let editor_extent = primary
            .filter(|p| {
                matches!(p.channel, EGBufferChannel::Deferred) && !p.editor_triangles.is_empty()
            })
            .map(|p| [p.rect[2], p.rect[3]]);
        self.editor
            .prepare_targets(&rhi.device, editor_extent, editor_samples)
            .map_err(|e| format!("Prepare editor coverage: {e}"))?;
        self.editor
            .prepare(
                rhi,
                primary.map_or(&[][..], |pass| pass.editor_triangles.as_slice()),
            )
            .map_err(|e| format!("Stage editor primitives: {e}"))?;
        self.materials.trim();
        self.dynamic_pipelines.retain(|pipeline| {
            pipeline.code.strong_count() > 0
                && pipeline
                    .vertex_code
                    .as_ref()
                    .is_none_or(|v| v.strong_count() > 0)
        });
        self.permutations
            .retain(|(code, _)| code.strong_count() > 0);
        self.views.resize_with(1 + additional.len(), || None);
        let requests =
            std::iter::once(primary).chain(additional.iter().map(|v| v.base_pass.as_ref()));
        for (index, request) in requests.enumerate() {
            let previous = self.views[index].take();
            if let Some(pass) = request {
                let prepared = self
                    .prepare_view(
                        rhi,
                        index,
                        previous,
                        pass,
                        if index == 0 { output_size } else { None },
                        if index == 0 {
                            scene_color.as_ref()
                        } else {
                            None
                        },
                    )
                    .map_err(|e| format!("Prepare pane {index}: {e}"))?;
                self.views[index] = Some(prepared);
            }
        }
        // Release depth tables belonging to resized or closed panes.
        self.permutations.retain(|(_, pipeline)| {
            pipeline.scene_depth.as_ref().is_none_or(|depth| {
                self.views
                    .iter()
                    .flatten()
                    .any(|view| &view.textures.depth == depth)
            }) && pipeline.sky_light.as_ref().is_none_or(|sky| {
                self.views
                    .iter()
                    .flatten()
                    .any(|view| view.textures.sky_cubemap() == sky)
            }) && pipeline.custom_depth.as_ref().is_none_or(|cd| {
                self.views
                    .iter()
                    .flatten()
                    .any(|view| &view.textures.custom_depth == cd)
            }) && pipeline.custom_stencil.as_ref().is_none_or(|cs| {
                self.views
                    .iter()
                    .flatten()
                    .any(|view| &view.textures.custom_depth == cs)
            }) && pipeline
                .scene_color
                .as_ref()
                .is_none_or(|sc| scene_color.as_ref().is_some_and(|live| live == sc))
        });
        Ok(())
    }

    /// Keep attachment lifetimes independent while sharing identical geometry between panes.
    fn prepare_view(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        index: usize,
        mut previous: Option<FPassView>,
        pass: &FRHIBasePass,
        output_size: Option<[u32; 2]>,
        scene_color: Option<&ID3D12Resource>,
    ) -> Result<FPassView, String> {
        let [l, t, w, h] = pass.rect;
        let offscreen = index == 0 && matches!(pass.channel, EGBufferChannel::Deferred);
        let display_size = if offscreen {
            output_size.unwrap_or([w, h])
        } else {
            [w, h]
        };
        if display_size.iter().any(|&n| n == 0 || n > 16384) {
            return Err(format!("Invalid view family extent {display_size:?}"));
        }
        if w == 0
            || h == 0
            || w > 16384
            || h > 16384
            || (!offscreen
                && (l.saturating_add(w) > rhi.size.0 || t.saturating_add(h) > rhi.size.1))
            || pass.transform.as_flattened().iter().any(|v| !v.is_finite())
        {
            return Err(format!("Invalid GBuffer view {:?}", pass.rect));
        }
        if self.shared.is_none() {
            let (white, srv) = wireframe::FWireframePass::white(rhi)
                .map_err(|e| format!("GBuffer white material: {e}"))?;
            let quad = preview::FTexturePreview::geometry(rhi)
                .map_err(|e| format!("GBuffer resolve quad: {e}"))?;
            let decal_cube =
                FDecalCube::new(rhi).map_err(|e| format!("GBuffer decal cube: {e}"))?;
            self.shared = Some(FSharedResources {
                _white: white,
                srv,
                quad,
                decal_cube,
            });
        }
        let deferred = matches!(pass.channel, EGBufferChannel::Deferred);
        let compatible = |v: &FPassView| v.stream.matches(&pass.geometry, deferred);
        let cached = previous
            .as_ref()
            .filter(|v| compatible(v))
            .or_else(|| self.views[..index].iter().flatten().find(|v| compatible(v)));
        let stream = if let Some(old) = cached {
            old.stream.clone()
        } else {
            let upload = FGeometryUpload::new(rhi, pass.geometry.clone(), deferred)
                .map_err(|e| format!("Create indexed stream: {e}"))?;
            let stream = upload.stream();
            self.uploads.push(upload);
            stream
        };
        let dynamic = if let Some(extra) = &pass.dynamic_geometry {
            if !deferred
                || extra.first_section >= pass.sections.len()
                || extra.geometry.indices.is_empty()
            {
                return Err("Invalid dynamic geometry range".into());
            }
            let matches = |view: &FPassView| {
                view.dynamic
                    .as_ref()
                    .is_some_and(|(_, buf)| buf.matches(&extra.geometry, true))
            };
            let prior = previous.as_ref().filter(|view| matches(view)).or_else(|| {
                self.views[..index]
                    .iter()
                    .flatten()
                    .find(|view| matches(view))
            });
            let stream = if let Some((_, stream)) = prior.and_then(|v| v.dynamic.as_ref()) {
                stream.clone()
            } else {
                let upload = FGeometryUpload::new(rhi, extra.geometry.clone(), true)
                    .map_err(|e| format!("Create dynamic vertex stream: {e}"))?;
                let stream = upload.stream();
                self.uploads.push(upload);
                stream
            };
            Some((extra.first_section, stream))
        } else {
            None
        };
        let shadow_materials = if pass.shadows.projections.is_empty() {
            Vec::new()
        } else {
            pass.sections
                .iter()
                .map(|section| section.shadow_depth.as_ref().map(Arc::downgrade))
                .collect::<Vec<_>>()
        };
        let reusable = previous.as_ref().filter(|old| {
            old.shadow_valid
                && !pass.shadows.animated
                && !old.shadows.animated
                && old.textures.color.sizes == [w, h]
                && Arc::ptr_eq(&stream, &old.stream)
                && old.shadows.extent == pass.shadows.extent
        });
        let cached_shadows = pass
            .shadows
            .projections
            .iter()
            .enumerate()
            .map(|(index, face)| {
                reusable.is_some_and(|old| old.matches_shadow(index, face, &shadow_materials))
            })
            .collect();
        let card_capture = FCardPass::prepare(
            rhi,
            &pass.card_capture,
            previous.as_mut().and_then(|v| v.card_capture.take()),
        )
        .map_err(|e| format!("Prepare card capture for view {index}: {e}"))?;
        let mut textures = match previous {
            Some(old)
                if old.textures.color.sizes == [w, h]
                    && old.textures.family_extent == display_size =>
            {
                old.textures
            }
            _ => FSceneTextures::new(rhi, [w, h], display_size)
                .map_err(|e| format!("GBuffer allocation: {e}"))?,
        };
        textures.near_clip = pass.transform[3][2];
        textures.set_surface_cache(
            &rhi.device,
            card_capture.as_ref().map(|cards| &cards.physical),
        );
        textures
            .prepare_shadow(&rhi.device, pass.shadows.extent)
            .map_err(|e| format!("Prepare hardware shadows: {e}"))?;
        textures.prepare_light_tables(
            &rhi.device,
            rhi.ggx_ltc_mat.as_ref(),
            rhi.ggx_ltc_amp.as_ref(),
            rhi.ies_atlas.as_ref().map(|(d, t, s)| (*d, t, *s)),
        );
        textures.prepare_post_process_textures(
            &rhi.device,
            rhi.eye.active_texture(
                rhi.color_grading_lut.as_ref(),
                super::texture::EPostProcessTextureSlot::GradingLut,
            ),
            rhi.eye.active_texture(
                rhi.bloom_dirt_mask.as_ref(),
                super::texture::EPostProcessTextureSlot::BloomDirtMask,
            ),
        );
        let sections = self
            .prepare_sections(rhi, pass, &textures, scene_color)
            .map_err(|e| format!("Bind GBuffer sections: {e}"))?;
        let (decals, _receives_decals_mask) = self
            .prepare_decals(rhi, pass, &textures, scene_color)
            .map_err(|e| format!("Bind deferred decals: {e}"))?;
        let [x, y, z] = pass.origin;
        let [a, b, c] = pass.forward;
        let mut camera = [0.; 25];
        camera[..8].copy_from_slice(&[x, y, z, pass.clock[0], a, b, c, pass.clock[1]]);
        camera[24] = f32::from_bits(rhi.view_frame_index & 7);
        camera[8..24].copy_from_slice(pass.sv_position_to_translated_world.as_flattened());
        let mut translucent: Vec<_> = pass
            .sections
            .iter()
            .enumerate()
            .filter_map(|(index, section)| {
                section
                    .translucent_distance
                    .filter(|_| !section.spans.is_empty())
                    .map(|d| (index, d))
            })
            .collect();
        translucent.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut modulation = Vec::new();
        translucent.retain(|&(index, _)| {
            if pass.sections[index]
                .pixel_shader
                .as_ref()
                .is_some_and(|shader| shader.attachment == 7)
            {
                modulation.push(index);
                false
            } else {
                true
            }
        });
        Ok(FPassView {
            wpo_camera: std::array::from_fn(|k| pass.origin[k] - pass.geometry_origin[k]),
            view_axes: [pass.right, pass.up, pass.forward],
            card_capture,
            dynamic,
            shadows: pass.shadows.clone(),
            cached_shadows,
            shadow_valid: false,
            shadow_materials,
            translucent,
            modulation,
            decals,
            _receives_decals_mask,
            camera,
            textures,
            stream,
            sections,
            rect: pass.rect,
            transform: pass.transform,
            channel: pass.channel,
        })
    }

    /// Resolve or compile and cache the graphics root signature and PSO for one MD_PostProcess shader.
    fn resolve_post_process_pipeline(
        cache: &mut Vec<FPostProcessMaterialCacheEntry>,
        device: &ID3D12Device,
        shader: &rhi::FRHIMaterialShader,
        total_srvs: u32,
    ) -> Result<(ID3D12RootSignature, ID3D12PipelineState), String> {
        if let Some(entry) = cache.iter().find(|p| p.matches(shader)) {
            return Ok((entry.root.clone(), entry.state.clone()));
        }
        let root = create_decal_signature(device, !shader.uniforms.is_empty(), total_srvs)?;
        let state = create_post_process_pso(device, &root, shader)?;
        let vs = shader
            .vertex_code
            .as_ref()
            .ok_or("Missing post-process VS")?;
        cache.push(FPostProcessMaterialCacheEntry {
            vertex_code: Arc::downgrade(vs),
            code: Arc::downgrade(&shader.code),
            textures: shader.resources.len(),
            dynamic: !shader.uniforms.is_empty(),
            scene_depth: shader.scene_depth,
            sky_light: shader.sky_light,
            scene_color: shader.scene_color,
            custom_depth: shader.custom_depth,
            custom_stencil: shader.custom_stencil,
            root: root.clone(),
            state: state.clone(),
        });
        Ok((root, state))
    }

    /// Prepare active ambient cubemaps, lens flare output view, and BeforeTonemapping blendables.
    pub(super) fn prepare_post_process(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        cubes: &[rhi::FRHIPostProcessCube<'_>],
        draws: &[rhi::FRHIPostProcessMaterialDraw],
        scene_color: Option<&ID3D12Resource>,
    ) -> Result<(), String> {
        self.post_process_materials.clear();
        self.post_process_pipelines
            .retain(|p| p.code.strong_count() > 0 && p.vertex_code.strong_count() > 0);
        let flare_res = rhi.eye.lens_flare_resource();
        if let Some(view) = self.views.first_mut().and_then(Option::as_mut) {
            let mut active = [None; 4];
            for (slot, cube) in cubes.iter().take(4).enumerate() {
                if let Some((_, tex)) = rhi.ambient_cubemaps.iter().find(|(d, _)| *d == cube.digest)
                {
                    active[slot] = Some((cube.digest, tex));
                }
            }
            view.textures.prepare_ambient_cubemaps(&rhi.device, active);
            view.textures.set_lens_flare_view(&rhi.device, flare_res);
        }
        let Some(view) = self.views.first().and_then(Option::as_ref) else {
            return Ok(());
        };
        if !draws.iter().any(|d| d.weight > 0.0) {
            return Ok(());
        }
        FPostProcessMaterialTarget::prepare(
            &mut self.post_process_target,
            &rhi.device,
            [view.rect[2], view.rect[3]],
        )?;
        for draw in draws.iter().filter(|d| d.weight > 0.0) {
            let shader = &draw.shader;
            if shader.scene_color && scene_color.is_none() {
                return Err("PostProcess material requires HDR SceneColor".into());
            }
            let srvs = shader_resource_view::FMaterialSceneSRVs {
                depth: shader.scene_depth.then_some(&view.textures.depth),
                sky_light: shader.sky_light.then_some(view.textures.sky_cubemap()),
                scene_color: shader.scene_color.then_some(scene_color).flatten(),
                custom_depth: shader.custom_depth.then_some(&view.textures.custom_depth),
                custom_stencil: shader.custom_stencil.then_some(&view.textures.custom_depth),
                primitive_id: None,
                receives_decals: None,
            };
            let total_srvs = (shader.resources.len() + srvs.count()) as u32;
            let (root, state) = Self::resolve_post_process_pipeline(
                &mut self.post_process_pipelines,
                &rhi.device,
                shader,
                total_srvs,
            )?;
            let heap = self
                .materials
                .table(rhi, &shader.resources, srvs)
                .map_err(|e| format!("Bind post-process SRVs: {e}"))?;
            let uniforms = FD3D12UniformBuffer::material(rhi, &shader.uniforms)
                .map_err(|e| format!("Bind post-process constants: {e}"))?;
            self.post_process_materials
                .push(FPreparedPostProcessMaterial {
                    weight: draw.weight,
                    need_depth: shader.scene_depth,
                    need_scene_color: shader.scene_color,
                    root,
                    state,
                    heap,
                    uniforms,
                });
        }
        Ok(())
    }

    /// Report whether active BeforeTonemapping blendable materials were prepared for this view.
    pub(super) fn has_post_process_materials(&self) -> bool {
        !self.post_process_materials.is_empty() && self.post_process_target.is_some()
    }

    /// Execute prepared MD_PostProcess materials sequentially and blend onto un-pre-exposed SceneColor.
    pub(super) fn record_post_process_materials(
        &self,
        list: &ID3D12GraphicsCommandList,
        scene_color: &ID3D12Resource,
        comp_root: &ID3D12RootSignature,
        comp_pso: &ID3D12PipelineState,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let Some(view) = self.views.first().and_then(Option::as_ref) else {
            return Ok(());
        };
        let Some(target) = self.post_process_target.as_ref() else {
            return Ok(());
        };
        let shared = self.shared.as_ref().ok_or("Missing BasePass shared heap")?;
        let [w, h] = target.extent;
        for draw in &self.post_process_materials {
            dump.begin("PostProcessing/PostProcessMaterial", &["SceneColor"]);
            Self::draw_post_process_material(list, view, target, draw, scene_color, &shared.srv);
            Self::compose_post_process_material(
                list,
                target,
                scene_color,
                comp_root,
                comp_pso,
                draw.weight,
                [w, h],
            );
            dump.end();
        }
        Ok(())
    }

    /// Rasterize one fullscreen MD_PostProcess material into the temporary RGBA16F render target.
    fn draw_post_process_material(
        list: &ID3D12GraphicsCommandList,
        view: &FPassView,
        target: &FPostProcessMaterialTarget,
        draw: &FPreparedPostProcessMaterial,
        scene_color: &ID3D12Resource,
        fallback_srv: &ID3D12DescriptorHeap,
    ) {
        let [w, h] = target.extent;
        let view_size = [
            w as f32,
            h as f32,
            1.0 / w.max(1) as f32,
            1.0 / h.max(1) as f32,
        ];
        let viewport = D3D12_VIEWPORT {
            Width: w as f32,
            Height: h as f32,
            MaxDepth: 1.,
            ..Default::default()
        };
        let scissor = RECT {
            left: 0,
            top: 0,
            right: w as i32,
            bottom: h as i32,
        };
        FD3D12DynamicRHI::transition(
            list,
            &target.texture,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        if draw.need_depth {
            FD3D12DynamicRHI::transition(
                list,
                &view.textures.depth,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            );
        }
        if draw.need_scene_color {
            FD3D12DynamicRHI::transition(
                list,
                scene_color,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            );
        }
        #[allow(unsafe_code)]
        // SAFETY: Target RT, SRV heaps, and constants remain retained on the frame through execution.
        unsafe {
            let rtv = target.rtv.GetCPUDescriptorHandleForHeapStart();
            let heap = draw.heap.as_ref().unwrap_or(fallback_srv);
            list.RSSetViewports(&[viewport]);
            list.RSSetScissorRects(&[scissor]);
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.SetGraphicsRootSignature(&draw.root);
            list.SetPipelineState(&draw.state);
            list.SetGraphicsRoot32BitConstants(0, 4, view_size.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(2, 25, view.camera.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstant(2, 1.0f32.to_bits(), 25);
            if let Some(buffer) = &draw.uniforms {
                buffer.bind(list);
            }
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetGraphicsRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
            list.DrawInstanced(3, 1, 0, 0);
            list.OMSetRenderTargets(0, None, false, None);
        }
        if draw.need_scene_color {
            FD3D12DynamicRHI::transition(
                list,
                scene_color,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
        }
        if draw.need_depth {
            FD3D12DynamicRHI::transition(
                list,
                &view.textures.depth,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
        }
        FD3D12DynamicRHI::transition(
            list,
            &target.texture,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
    }

    /// Composite the rendered post-process target back onto SceneColor using the blendable weight.
    fn compose_post_process_material(
        list: &ID3D12GraphicsCommandList,
        target: &FPostProcessMaterialTarget,
        scene_color: &ID3D12Resource,
        comp_root: &ID3D12RootSignature,
        comp_pso: &ID3D12PipelineState,
        weight: f32,
        [w, h]: [u32; 2],
    ) {
        let constants = [w, h, weight.to_bits(), 0];
        #[allow(unsafe_code)]
        // SAFETY: Scratch SRV heap and SceneColor UAV are live and in compute-readable/writable states.
        unsafe {
            list.SetComputeRootSignature(comp_root);
            list.SetPipelineState(comp_pso);
            list.SetDescriptorHeaps(&[Some(target.srv.clone())]);
            list.SetComputeRoot32BitConstants(0, 4, constants.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, target.srv.GetGPUDescriptorHandleForHeapStart());
            list.SetComputeRootUnorderedAccessView(2, scene_color.GetGPUVirtualAddress());
            list.Dispatch(w.div_ceil(8), h.div_ceil(8), 1);
        }
        FD3D12DynamicRHI::uav_barrier(list);
    }

    /// Upload ReceivesDecalsMask bitset and prepare cached PSOs for all active decals in the view.
    fn prepare_decals(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        pass: &FRHIBasePass,
        textures: &FSceneTextures,
        scene_color: Option<&ID3D12Resource>,
    ) -> Result<(Vec<FPreparedDecal>, Option<ID3D12Resource>), String> {
        if pass.decals.is_empty() {
            return Ok((Vec::new(), None));
        }
        let words: &[u32] = if pass.receives_decals_mask.is_empty() {
            &[u32::MAX]
        } else {
            &pass.receives_decals_mask
        };
        let bytes = bytemuck::cast_slice(words);
        let mask_res = rhi
            .buffer(bytes.len().max(4), D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate receives decals mask: {e}"))?;
        FD3D12DynamicRHI::upload_regions(&mask_res, &[(0, bytes)])
            .map_err(|e| format!("Upload receives decals mask: {e}"))?;
        let mut prepared = Vec::with_capacity(pass.decals.len());
        self.decal_pipelines
            .retain(|p| p.code.strong_count() > 0 && p.vertex_code.strong_count() > 0);
        for draw in &pass.decals {
            let shader = &draw.shader;
            if shader.scene_color && scene_color.is_none() {
                return Err("Decal requires HDR SceneColor buffer".into());
            }
            let srvs = shader_resource_view::FMaterialSceneSRVs {
                depth: Some(&textures.depth),
                sky_light: shader.sky_light.then_some(textures.sky_cubemap()),
                scene_color: shader.scene_color.then_some(scene_color).flatten(),
                custom_depth: shader.custom_depth.then_some(&textures.custom_depth),
                custom_stencil: shader.custom_stencil.then_some(&textures.custom_depth),
                primitive_id: Some(&textures.images[4]),
                receives_decals: Some((&mask_res, words.len() as u32)),
            };
            let total_srvs = (shader.resources.len() + srvs.count()) as u32;
            let (root, state) = if let Some(entry) = self
                .decal_pipelines
                .iter()
                .find(|p| p.matches(shader, draw.determinant_negative))
            {
                (entry.root.clone(), entry.state.clone())
            } else {
                let root =
                    create_decal_signature(&rhi.device, !shader.uniforms.is_empty(), total_srvs)?;
                let state =
                    create_decal_pso(&rhi.device, &root, shader, draw.determinant_negative)?;
                self.decal_pipelines.push(FDecalCacheEntry {
                    vertex_code: Arc::downgrade(
                        shader.vertex_code.as_ref().ok_or("Missing decal VS")?,
                    ),
                    code: Arc::downgrade(&shader.code),
                    textures: shader.resources.len(),
                    dynamic: !shader.uniforms.is_empty(),
                    outputs: shader.decal_outputs,
                    modulate: shader.decal_modulate,
                    alpha_composite: shader.decal_alpha_composite,
                    cull_front: draw.determinant_negative,
                    scene_depth: true,
                    sky_light: shader.sky_light,
                    scene_color: shader.scene_color,
                    custom_depth: shader.custom_depth,
                    custom_stencil: shader.custom_stencil,
                    root: root.clone(),
                    state: state.clone(),
                });
                (root, state)
            };
            let heap = self
                .materials
                .table(rhi, &shader.resources, srvs)
                .map_err(|e| format!("Bind decal SRVs: {e}"))?;
            let uniforms = FD3D12UniformBuffer::material(rhi, &shader.uniforms)
                .map_err(|e| format!("Bind decal constants: {e}"))?;
            prepared.push(FPreparedDecal {
                constants: pack_decal_constants(draw),
                pipeline: FDecalPipeline {
                    root,
                    state,
                    heap,
                    uniforms,
                },
            });
        }
        Ok((prepared, Some(mask_res)))
    }

    /// Draw sorted projected decal boxes over BeforeLighting targets using read-only SceneDepth.
    fn draw_decals(list: &ID3D12GraphicsCommandList, view: &FPassView, shared: &FSharedResources) {
        let sign = 1.0f32.to_bits();
        #[allow(unsafe_code)]
        // SAFETY: The static decal cube buffers and decal pipelines live through submission.
        unsafe {
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.IASetVertexBuffers(0, Some(&[shared.decal_cube.vbv]));
            list.IASetIndexBuffer(Some(&shared.decal_cube.ibv));
            for decal in &view.decals {
                let heap = decal.pipeline.heap.as_ref().unwrap_or(&shared.srv);
                list.SetGraphicsRootSignature(&decal.pipeline.root);
                list.SetPipelineState(&decal.pipeline.state);
                list.SetGraphicsRoot32BitConstants(0, 32, decal.constants.as_ptr().cast(), 0);
                list.SetGraphicsRoot32BitConstants(2, 25, view.camera.as_ptr().cast(), 0);
                list.SetGraphicsRoot32BitConstant(2, sign, 25);
                if let Some(buffer) = &decal.pipeline.uniforms {
                    buffer.bind(list);
                }
                list.SetDescriptorHeaps(&[Some(heap.clone())]);
                list.SetGraphicsRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
                list.DrawIndexedInstanced(36, 1, 0, 0, 0);
            }
        }
    }
    /// Convert projected winding into the native counterclockwise front-face convention.
    fn set_cull_mode(
        desc: &mut D3D12_GRAPHICS_PIPELINE_STATE_DESC,
        mode: rhi::ERasterizerCullMode,
    ) {
        desc.RasterizerState.FrontCounterClockwise = TRUE;
        desc.RasterizerState.CullMode = match mode {
            rhi::ERasterizerCullMode::None => D3D12_CULL_MODE_NONE,
            rhi::ERasterizerCullMode::Clockwise => D3D12_CULL_MODE_BACK,
            rhi::ERasterizerCullMode::CounterClockwise => D3D12_CULL_MODE_FRONT,
        };
    }

    /// Route translated positions, UVs and encoded normals through the native SimpleElement vertex stage.
    fn material_pipeline(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        code: &Arc<rhi::FRHIMaterialShader>,
        bindings: FMaterialBindings<'_>,
        raster_mode: Option<rhi::ERasterizerCullMode>,
    ) -> Result<FMaterialPipeline, String> {
        let key = std::sync::Arc::downgrade(code);
        if let Some((_, pipeline)) = self.permutations.iter().find(|(owner, pipeline)| {
            owner.ptr_eq(&key)
                && pipeline.raster_mode == raster_mode
                && pipeline.custom_target == bindings.custom_target
                && pipeline.scene_depth.as_ref() == bindings.scene_depth
                && pipeline.sky_light.as_ref() == bindings.sky_light
                && pipeline.scene_color.as_ref() == bindings.scene_color
                && pipeline.custom_depth.as_ref() == bindings.custom_depth
                && pipeline.custom_stencil.as_ref() == bindings.custom_stencil
        }) {
            return Ok(pipeline.clone());
        }
        let uniforms = FD3D12UniformBuffer::material(rhi, &code.uniforms)
            .map_err(|e| format!("Material CBV: {e}"))?;
        let mut layout = FSimpleElementBuffers::layout().to_vec();
        let deferred_stream = code.attachment >= 3;
        if code.separate_color {
            layout[1].Format = DXGI_FORMAT_R8G8B8A8_UNORM;
            layout[1].AlignedByteOffset = if deferred_stream { 56 } else { 80 };
        } else {
            layout[1].AlignedByteOffset = 0;
        }
        layout[2].AlignedByteOffset = if deferred_stream { 48 } else { 72 };
        layout[3].Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
        layout[3].AlignedByteOffset =
            if code.tangent_space || code.vertex_color || code.extra_uv[0] != 0 {
                32
            } else {
                0
            };
        layout[4].Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
        layout[4].AlignedByteOffset = 16;
        let extra_uv_regs = FDynamicPipeline::extra_uv_regs(code);
        if code.separate_extra_uv {
            layout.push(D3D12_INPUT_ELEMENT_DESC {
                SemanticName: windows::core::s!("ATTRIBUTE"),
                SemanticIndex: 5,
                Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                AlignedByteOffset: if deferred_stream { 60 } else { 84 },
                InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
                ..Default::default()
            });
        }
        for reg in 0..extra_uv_regs {
            layout.push(D3D12_INPUT_ELEMENT_DESC {
                SemanticName: windows::core::s!("ATTRIBUTE"),
                SemanticIndex: 6 + u32::from(reg),
                Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                InputSlot: 1,
                AlignedByteOffset: u32::from(reg) * 16,
                InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
                ..Default::default()
            });
        }
        let srvs = bindings.srvs();
        let heap = self
            .materials
            .table(rhi, &code.resources, srvs)
            .map_err(|e| format!("Prepare material textures: {e}"))?;
        let shared = self
            .dynamic_pipelines
            .iter()
            .find(|entry| entry.matches(code, raster_mode, bindings.custom_target))
            .map(|p| (p.root.clone(), p.state.clone()))
            .or_else(|| {
                self.permutations.iter().find_map(|(owner, existing)| {
                    let shader = owner.upgrade()?;
                    (existing.raster_mode == raster_mode
                        && existing.custom_target == bindings.custom_target
                        && shader.attachment == code.attachment
                        && (shader.extra_uv[0] != 0) == (code.extra_uv[0] != 0)
                        && FDynamicPipeline::extra_uv_regs(&shader) == extra_uv_regs
                        && shader.vertex_color == code.vertex_color
                        && shader.separate_color == code.separate_color
                        && shader.separate_extra_uv == code.separate_extra_uv
                        && shader.tangent_space == code.tangent_space
                        && shader.scene_depth == code.scene_depth
                        && shader.sky_light == code.sky_light
                        && shader.scene_color == code.scene_color
                        && shader.custom_depth == code.custom_depth
                        && shader.custom_stencil == code.custom_stencil
                        && shader.resources.len() == code.resources.len()
                        && shader.code == code.code
                        && shader.vertex_code == code.vertex_code)
                        .then(|| (existing.root.clone(), existing.state.clone()))
                })
            });
        if let Some((root, state)) = shared {
            let pipeline = FMaterialPipeline {
                scene_depth: bindings.scene_depth.cloned(),
                sky_light: bindings.sky_light.cloned(),
                scene_color: bindings.scene_color.cloned(),
                custom_depth: bindings.custom_depth.cloned(),
                custom_stencil: bindings.custom_stencil.cloned(),
                custom_target: bindings.custom_target,
                uniforms,
                heap,
                root,
                state,
                raster_mode,
            };
            self.permutations.push((key, pipeline.clone()));
            return Ok(pipeline);
        }
        let count = u32::try_from(code.resources.len() + srvs.count())
            .map_err(|e| format!("Texture count: {e}"))?;
        let root = if code.attachment == 6 {
            FSimpleElementBuffers::material_signature(&rhi.device, true, true, count.max(1), true)
                .map_err(|e| format!("Card root signature: {e}"))?
        } else if count <= 1 {
            self.geometry_root.clone()
        } else {
            FSimpleElementBuffers::texture_signature(&rhi.device, true, true, count)
                .map_err(|e| format!("Material texture range: {e}"))?
        };
        let state = FD3D12DynamicRHI::graphics_pipeline(
            &rhi.device,
            &root,
            code.vertex_code.as_deref().unwrap_or(&self.vertex_code),
            &code.code,
            |desc| {
                desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
                    pInputElementDescs: layout.as_ptr(),
                    NumElements: layout.len() as u32,
                };
                if let Some(mode) = raster_mode {
                    Self::set_cull_mode(desc, mode);
                }
                if code.attachment == 5 && raster_mode.is_some() {
                    desc.NumRenderTargets = 0;
                    desc.RTVFormats[0] = DXGI_FORMAT_UNKNOWN;
                } else if code.attachment == 6 {
                    let formats = render_target::FCardCaptureAtlas::FORMATS;
                    desc.NumRenderTargets = formats.len() as u32;
                    desc.RTVFormats[..formats.len()].copy_from_slice(&formats);
                } else if code.attachment == 5 {
                    desc.RTVFormats[0] = FSceneTextures::FORMATS[FSceneTextures::SELECTION];
                } else if code.attachment == 7 {
                    desc.RTVFormats[0] = FSceneTextures::FORMATS[FSceneTextures::MODULATION];
                    let blend = &mut desc.BlendState.RenderTarget[0];
                    blend.BlendEnable = TRUE;
                    blend.SrcBlend = D3D12_BLEND_DEST_COLOR;
                    blend.DestBlend = D3D12_BLEND_ZERO;
                    blend.SrcBlendAlpha = D3D12_BLEND_ZERO;
                    blend.DestBlendAlpha = D3D12_BLEND_ONE;
                    blend.RenderTargetWriteMask = (D3D12_COLOR_WRITE_ENABLE_RED.0
                        | D3D12_COLOR_WRITE_ENABLE_GREEN.0
                        | D3D12_COLOR_WRITE_ENABLE_BLUE.0)
                        as u8;
                } else if code.attachment == 4 {
                    desc.RTVFormats[0] = FSceneTextures::FORMATS[FSceneTextures::TRANSLUCENCY];
                    let blend = &mut desc.BlendState.RenderTarget[0];
                    blend.BlendEnable = TRUE;
                    blend.SrcBlend = D3D12_BLEND_ONE;
                    blend.DestBlend = D3D12_BLEND_INV_SRC_ALPHA;
                    blend.SrcBlendAlpha = D3D12_BLEND_ZERO;
                    blend.DestBlendAlpha = D3D12_BLEND_INV_SRC_ALPHA;
                } else if code.attachment == 3 {
                    desc.NumRenderTargets = FSceneTextures::DEFERRED.len() as u32;
                    for (i, index) in FSceneTextures::DEFERRED.into_iter().enumerate() {
                        desc.RTVFormats[i] = FSceneTextures::FORMATS[index];
                    }
                } else {
                    desc.RTVFormats[0] = FSceneTextures::FORMATS[code.attachment];
                }
                if bindings.custom_target {
                    desc.DSVFormat = DXGI_FORMAT_D24_UNORM_S8_UINT;
                    desc.DepthStencilState.DepthEnable = TRUE;
                    desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
                    desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_GREATER_EQUAL;
                    desc.DepthStencilState.StencilEnable = TRUE;
                    desc.DepthStencilState.StencilReadMask = 0xff;
                    desc.DepthStencilState.StencilWriteMask = 0xff;
                    let op = D3D12_DEPTH_STENCILOP_DESC {
                        StencilFailOp: D3D12_STENCIL_OP_KEEP,
                        StencilDepthFailOp: D3D12_STENCIL_OP_KEEP,
                        StencilPassOp: D3D12_STENCIL_OP_REPLACE,
                        StencilFunc: D3D12_COMPARISON_FUNC_ALWAYS,
                    };
                    desc.DepthStencilState.FrontFace = op;
                    desc.DepthStencilState.BackFace = op;
                } else {
                    desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
                    desc.DepthStencilState.DepthEnable = TRUE;
                    desc.DepthStencilState.DepthWriteMask = if matches!(code.attachment, 4 | 7) {
                        D3D12_DEPTH_WRITE_MASK_ZERO
                    } else {
                        D3D12_DEPTH_WRITE_MASK_ALL
                    };
                    desc.DepthStencilState.DepthFunc = if code.attachment == 6 {
                        D3D12_COMPARISON_FUNC_GREATER
                    } else {
                        D3D12_COMPARISON_FUNC_GREATER_EQUAL
                    };
                }
            },
        )
        .map_err(|e| {
            format!(
                "Create material PSO (attach={} res={} srvs={} vs={} sepC={} sepUV={} custom={}): {e}",
                code.attachment,
                code.resources.len(),
                srvs.count(),
                code.vertex_code.is_some(),
                code.separate_color,
                code.separate_extra_uv,
                bindings.custom_target
            )
        })?;
        if uniforms.is_some() || code.vertex_code.is_some() {
            self.dynamic_pipelines.push(FDynamicPipeline {
                vertex_code: code.vertex_code.as_ref().map(Arc::downgrade),
                code: Arc::downgrade(&code.code),
                attachment: code.attachment,
                textures: code.resources.len(),
                extra_uv: code.extra_uv[0] != 0,
                extra_uv_regs,
                vertex_color: code.vertex_color,
                separate_color: code.separate_color,
                separate_extra_uv: code.separate_extra_uv,
                tangent_space: code.tangent_space,
                scene_depth: code.scene_depth,
                sky_light: code.sky_light,
                scene_color: code.scene_color,
                custom_depth: code.custom_depth,
                custom_stencil: code.custom_stencil,
                custom_target: bindings.custom_target,
                raster_mode,
                root: root.clone(),
                state: state.clone(),
            });
        }
        let pipeline = FMaterialPipeline {
            scene_depth: bindings.scene_depth.cloned(),
            sky_light: bindings.sky_light.cloned(),
            scene_color: bindings.scene_color.cloned(),
            custom_depth: bindings.custom_depth.cloned(),
            custom_stencil: bindings.custom_stencil.cloned(),
            custom_target: bindings.custom_target,
            uniforms,
            heap,
            root,
            state,
            raster_mode,
        };
        self.permutations.push((key, pipeline.clone()));
        Ok(pipeline)
    }

    /// Precompute PSO transitions for interleaved mirrored and ordinary instances.
    fn prepare_spans(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        section: &rhi::FRHIGBufferSection,
        primary: Option<&FMaterialPipeline>,
        attachment: usize,
    ) -> Result<Vec<FIndexedDraw>, String> {
        let mut states: [Option<ID3D12PipelineState>; 3] = std::array::from_fn(|_| None);
        let mut result = Vec::with_capacity(section.spans.len());
        let mut active = section.spans.first().map(|span| span.cull_mode);
        for span in &section.spans {
            let mode = span.cull_mode;
            let transition = if active == Some(mode) {
                None
            } else {
                let state = &mut states[mode as usize];
                if state.is_none() {
                    let variant =
                        if let (Some(code), Some(primary)) = (&section.pixel_shader, primary) {
                            if primary.raster_mode == Some(mode) {
                                primary.state.clone()
                            } else {
                                self.material_pipeline(rhi, code, primary.bindings(), Some(mode))
                                    .map_err(|e| format!("Resolve {mode:?} material: {e}"))?
                                    .state
                            }
                        } else {
                            self.geometry.get(attachment).ok_or_else(|| {
                                format!("Missing fixed pipeline for attachment {attachment}")
                            })?[mode as usize]
                                .clone()
                        };
                    *state = Some(variant);
                }
                active = Some(mode);
                state.clone()
            };
            result.push(FIndexedDraw {
                indices: span.indices.clone(),
                cull_mode: mode,
                transition,
                facing: span.facing,
            });
        }
        Ok(result)
    }

    /// Validate disjoint resident ranges and complete transient coverage and resolve only the material resources in use.
    fn prepare_sections(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        pass: &FRHIBasePass,
        scene_textures: &FSceneTextures,
        scene_color: Option<&ID3D12Resource>,
    ) -> Result<Vec<FSection>, String> {
        let mut sections = Vec::with_capacity(pass.sections.len());
        let mut card_modes = vec![[false; 3]; pass.sections.len()];
        for page in &pass.card_capture.pages {
            for draw in &page.sections {
                let modes = card_modes.get_mut(draw.section).ok_or_else(|| {
                    format!(
                        "Card page {} references missing section {}",
                        page.page_index, draw.section
                    )
                })?;
                modes[draw.cull_mode as usize] = true;
            }
        }
        let mut requested = vec![[false; 3]; pass.sections.len()];
        for face in &pass.shadows.projections {
            for draw in &face.draws {
                let modes = requested.get_mut(draw.section).ok_or_else(|| {
                    format!(
                        "Shadow face {} refers to missing section {}",
                        face.light, draw.section
                    )
                })?;
                modes[draw.cull_mode as usize] = true;
            }
        }
        let mut sparse = matches!(pass.channel, EGBufferChannel::Deferred);
        let mut cursor = 0;
        let mut expected_indices = pass.geometry.indices.len();
        for (index, section) in pass.sections.iter().enumerate() {
            if let Some(extra) = &pass.dynamic_geometry
                && index == extra.first_section
            {
                sparse = false;
                cursor = 0;
                expected_indices = extra.geometry.indices.len();
            }
            if section.first < cursor
                || (!sparse && section.first != cursor)
                || !section.first.is_multiple_of(3)
                || section.count == 0
                || !section.count.is_multiple_of(3)
            {
                return Err(format!("Invalid section at vertex {cursor}"));
            }
            cursor = section
                .first
                .checked_add(section.count)
                .ok_or("GBuffer section range overflow")?;
            if cursor as usize > expected_indices {
                return Err(format!(
                    "Indexed section {index} ends at {cursor} of {expected_indices}"
                ));
            }
            let mut start = section.first;
            for draw in &section.spans {
                let span = &draw.indices;
                if span.is_empty()
                    || span.start < start
                    || span.end > cursor
                    || !span.start.is_multiple_of(3)
                    || !span.end.is_multiple_of(3)
                {
                    return Err(format!(
                        "Invalid indexed draw {span:?} in {}..{cursor}",
                        section.first
                    ));
                }
                start = span.end;
            }
            let mut textures = [None, None];
            for (out, binding) in textures.iter_mut().zip(&section.textures) {
                if let Some(binding) = binding {
                    *out = Some(
                        self.materials
                            .resolve(rhi, binding)
                            .map_err(|e| format!("Section {}: {e}", section.first))?,
                    );
                }
            }
            let first_mode = section
                .spans
                .first()
                .map_or(rhi::ERasterizerCullMode::None, |span| span.cull_mode);
            let pipeline = if let Some(code) = &section.pixel_shader {
                let expected = match section.translucent_distance {
                    Some(d)
                        if d.is_finite()
                            && d >= 0.
                            && matches!(pass.channel, EGBufferChannel::Deferred) =>
                    {
                        if code.attachment == 7 { 7 } else { 4 }
                    }
                    Some(_) => {
                        return Err(format!("Invalid translucent section at {}", section.first));
                    }
                    None => pass.channel.attachment(),
                };
                if code.attachment != expected {
                    return Err("Material permutation requested on another attachment".into());
                }
                if code.scene_color && scene_color.is_none() {
                    return Err(format!(
                        "Section {} requires HDR SceneColor buffer",
                        section.first
                    ));
                }
                let bindings = FMaterialBindings {
                    scene_depth: (code.scene_depth && matches!(expected, 4 | 7))
                        .then_some(&scene_textures.depth),
                    sky_light: code.sky_light.then_some(scene_textures.sky_cubemap()),
                    scene_color: code.scene_color.then_some(scene_color).flatten(),
                    custom_depth: code.custom_depth.then_some(&scene_textures.custom_depth),
                    custom_stencil: code.custom_stencil.then_some(&scene_textures.custom_depth),
                    custom_target: false,
                };
                Some(
                    self.material_pipeline(rhi, code, bindings, Some(first_mode))
                        .map_err(|e| format!("Section {}: {e}", section.first))?,
                )
            } else {
                None
            };
            let spans = self
                .prepare_spans(rhi, section, pipeline.as_ref(), pass.channel.attachment())
                .map_err(|e| format!("Prepare winding for section {index}: {e}"))?;
            let selection = if let Some(code) = &section.selection_depth {
                if code.attachment != 5 || !matches!(pass.channel, EGBufferChannel::Deferred) {
                    return Err(format!(
                        "Invalid selection permutation at {}",
                        section.first
                    ));
                }
                Some(
                    self.material_pipeline(rhi, code, FMaterialBindings::default(), None)
                        .map_err(|e| format!("Selection section {}: {e}", section.first))?,
                )
            } else {
                None
            };
            let mut shadow = std::array::from_fn(|_| None);
            if let Some(code) = &section.shadow_depth {
                if !matches!(pass.channel, EGBufferChannel::Deferred)
                    || code.attachment != 5
                    || section.translucent_distance.is_some()
                {
                    return Err(format!(
                        "Invalid shadow depth material at {}",
                        section.first
                    ));
                }
                for mode in rhi::ERasterizerCullMode::ALL {
                    if requested[index][mode as usize] {
                        let pipeline = self
                            .material_pipeline(rhi, code, FMaterialBindings::default(), Some(mode))
                            .map_err(|e| {
                                format!("Shadow section {} ({mode:?}): {e}", section.first)
                            })?;
                        shadow[mode as usize] = Some(Box::new(pipeline));
                    }
                }
            } else if requested[index].iter().any(|enabled| *enabled) {
                return Err(format!("Missing depth shader for shadow section {index}"));
            }
            let mut card = std::array::from_fn(|_| None);
            if let Some(code) = &section.card_shader {
                if code.attachment != 6 || section.translucent_distance.is_some() {
                    return Err(format!("Invalid card shader at {}", section.first));
                }
                for mode in rhi::ERasterizerCullMode::ALL {
                    if card_modes[index][mode as usize] {
                        let pipeline = self
                            .material_pipeline(rhi, code, FMaterialBindings::default(), Some(mode))
                            .map_err(|e| {
                                format!("Card section {} ({mode:?}): {e}", section.first)
                            })?;
                        card[mode as usize] = Some(Box::new(pipeline));
                    }
                }
            } else if card_modes[index].iter().any(|enabled| *enabled) {
                return Err(format!("Missing card shader for section {index}"));
            }
            let custom_depth = if let Some((stencil, code)) = &section.custom_depth {
                if code.attachment != 5 || !matches!(pass.channel, EGBufferChannel::Deferred) {
                    return Err(format!(
                        "Invalid custom depth permutation at {}",
                        section.first
                    ));
                }
                let mut modes = std::array::from_fn(|_| None);
                for span in &section.spans {
                    let m = span.cull_mode as usize;
                    if modes[m].is_none() {
                        let pso = self
                            .material_pipeline(
                                rhi,
                                code,
                                FMaterialBindings {
                                    custom_target: true,
                                    ..Default::default()
                                },
                                Some(span.cull_mode),
                            )
                            .map_err(|e| format!("CustomDepth section {}: {e}", section.first))?;
                        modes[m] = Some(Box::new(pso));
                    }
                }
                Some((*stencil, modes))
            } else {
                None
            };
            sections.push(FSection {
                vertex_bounds: section.vertex_bounds,
                card,
                nanite: section.nanite,
                shadow,
                selection,
                custom_depth,
                opaque: section.translucent_distance.is_none(),
                spans,
                first_mode,
                pipeline,
                first: section.first,
                count: section.count,
                textures,
            });
        }
        if !sparse && cursor as usize != expected_indices {
            return Err(format!("GBuffer range ends at {cursor}"));
        }
        Ok(sections)
    }

    /// Distinguish prepared views from ordinary scene submissions.
    pub(super) fn active(&self) -> bool {
        self.views.iter().any(Option::is_some)
    }

    /// Bind both eye matrices and the color channel mapping.
    fn constants(
        list: &ID3D12GraphicsCommandList,
        transform: &[[f32; 4]; 4],
        view_data: Option<[[f32; 4]; 4]>,
        channel: Option<usize>,
    ) {
        let weights = preview::FTexturePreview::weights(channel);
        #[allow(unsafe_code)]
        // SAFETY: The root signature declares two vertex matrices and twenty pixel constants.
        unsafe {
            list.SetGraphicsRoot32BitConstants(0, 16, transform.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(
                0,
                16,
                view_data.as_ref().unwrap_or(transform).as_ptr().cast(),
                16,
            );
            list.SetGraphicsRoot32BitConstants(2, 20, weights.as_ptr().cast(), 0);
        }
    }

    /// Fold the Nanite packed view into the vertex matrix for the shared hardware rasterizer.
    fn packed_view(view: &FPassView) -> ([u32; 2], [[f32; 4]; 4]) {
        let [_, _, w, h] = view.rect;
        let extent = [w.next_multiple_of(8), h.next_multiple_of(8)];
        let [sx, sy] =
            std::array::from_fn(|i| f64::from([w, h][i]) * f64::from((extent[i] as f32).recip()));
        let offset = [(sx - 1.) as f32, (1. - sy) as f32];
        let mut transform = view.transform;
        for row in &mut transform {
            row[0] = row[0].mul_add(sx as f32, row[3] * offset[0]);
            row[1] = row[1].mul_add(sy as f32, row[3] * offset[1]);
        }
        (extent, transform)
    }

    /// Keep the active view scissor while switching between regular and packed raster projections.
    fn raster_extent(list: &ID3D12GraphicsCommandList, [width, height]: [u32; 2]) {
        #[allow(unsafe_code)]
        // SAFETY: The validated view dimensions fit the D3D12 viewport bounds after tile alignment.
        unsafe {
            list.RSSetViewports(&[D3D12_VIEWPORT {
                Width: width as f32,
                Height: height as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]);
        }
    }

    /// Coalesce adjacent sections with the same SRV without changing depth or primitive order.
    fn draw_sections(
        &self,
        list: &ID3D12GraphicsCommandList,
        view: &FPassView,
        attachment: usize,
        white: &ID3D12DescriptorHeap,
        default_pipeline: &[ID3D12PipelineState; 3],
    ) {
        let heap = |section: &FSection| {
            if let Some(table) = section.pipeline.as_ref().and_then(|p| p.heap.as_ref()) {
                return table.clone();
            }
            let source = match attachment {
                1 => section.textures[0].as_ref(),
                2 => section.textures[1].as_ref(),
                _ => None,
            };
            source.map_or_else(|| white.clone(), |s| s.heap.clone())
        };
        let [_, _, w, h] = view.rect;
        let (extent, packed) = Self::packed_view(view);
        let mut active = [w, h];
        let mut cursor = 0;
        while let Some(section) = view.sections.get(cursor) {
            if cursor == view.boundary() {
                view.bind_section(list, cursor)
            }
            if !section.opaque || section.spans.is_empty() {
                cursor += 1;
                continue;
            }
            let binding = heap(section);
            let mut count = section.count;
            let complete = section.complete();
            cursor += 1;
            while let Some(next) = view.sections.get(cursor) {
                if cursor == view.boundary()
                    || !complete
                    || next.nanite != section.nanite
                    || !next.opaque
                    || next.first_mode != section.first_mode
                    || next.facing() != section.facing()
                    || next.first != section.first + count
                    || !next.complete()
                    || section
                        .pipeline
                        .as_ref()
                        .is_some_and(|p| p.uniforms.is_some())
                    || next.pipeline.as_ref().is_some_and(|p| p.uniforms.is_some())
                    || section.vertex_bounds.is_some()
                    || next.vertex_bounds.is_some()
                    || heap(next) != binding
                    || next.pipeline.as_ref().map(|p| &p.state)
                        != section.pipeline.as_ref().map(|p| &p.state)
                {
                    break;
                }
                count += next.count;
                cursor += 1;
            }
            let target = if section.nanite { extent } else { [w, h] };
            if target != active {
                Self::raster_extent(list, target);
                active = target;
            }
            let transform = if section.nanite {
                &packed
            } else {
                &view.transform
            };
            #[allow(unsafe_code)]
            // SAFETY: Verified contiguous vertex ranges and retained heaps survive the submission fence.
            unsafe {
                if let Some(pso) = &section.pipeline {
                    list.SetGraphicsRootSignature(&pso.root);
                    if let Some(buffer) = &pso.uniforms {
                        buffer.bind(list)
                    }
                    Self::constants(list, transform, section.wpo_constants(view), None);
                    list.SetPipelineState(&pso.state);
                    list.SetGraphicsRoot32BitConstants(2, 25, view.camera.as_ptr().cast(), 0);
                    list.SetGraphicsRoot32BitConstant(
                        2,
                        section.facing().determinant().to_bits(),
                        25,
                    );
                } else {
                    list.SetGraphicsRootSignature(&self.geometry_root);
                    Self::constants(list, transform, None, None);
                    list.SetPipelineState(&default_pipeline[section.first_mode as usize]);
                }
                list.SetDescriptorHeaps(&[Some(binding.clone())]);
                list.SetGraphicsRootDescriptorTable(
                    1,
                    binding.GetGPUDescriptorHandleForHeapStart(),
                );
                if complete {
                    list.DrawIndexedInstanced(count, 1, section.first, 0, 0);
                } else {
                    section.draw(list, false);
                }
            }
        }
        if active != [w, h] {
            Self::raster_extent(list, [w, h]);
        }
    }

    /// Resolve by original view index so intermediate wireframe and compute panes remain independent.
    pub(super) fn resolve(&self, index: usize) -> Option<([u32; 6], u64)> {
        let view = self.views.get(index)?.as_ref()?;
        if matches!(view.channel, EGBufferChannel::Deferred) {
            return None;
        }
        let [l, t, w, h] = view.rect;
        Some(([l, t, w, h, w, h], view.textures.color.address()))
    }

    /// Locate the primary MRT set without treating visualization views as lit geometry.
    pub(super) fn deferred(&self) -> Option<&FSceneTextures> {
        self.views
            .first()?
            .as_ref()
            .filter(|v| matches!(v.channel, EGBufferChannel::Deferred))
            .map(|v| &v.textures)
    }

    /// Use row addresses from the same immutable scene upload as the tracing descriptors.
    pub(super) fn light_cards(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &[ID3D12PipelineState; 2],
        traversal: rhi::FRHILumenRayTracingSettings,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let Some(cards) = self
            .views
            .first()
            .and_then(Option::as_ref)
            .and_then(|v| v.card_capture.as_ref())
        else {
            return Ok(());
        };
        let [first, rows] = cards.tables[0];
        let [updates, words] = cards.lighting[0];
        let [tiles, count] = cards.lighting[8];
        if !rows.is_multiple_of(7) || !words.is_multiple_of(4) || count > words / 4 * 256 {
            return Err(format!(
                "Invalid lighting tables: {rows} card rows, {words} update words, {count} tiles"
            ));
        }
        let address =
            |n: usize| u32::try_from(n).map_err(|e| format!("Card lighting address {n}: {e}"));
        let [width, height] = cards.physical.size;
        let constants = [
            address(first + rows)?,
            address(updates)?,
            address(tiles)?,
            0,
            width,
            height,
            address(rows / 7)?,
            cards.diffuse_color_boost.to_bits(),
        ];
        cards
            .physical
            .shade_tiles(
                list,
                pipeline,
                render_target::FCardLightingParameters {
                    constants,
                    traversal,
                    count: address(count)?,
                    lights: [
                        address(cards.direct_lights[0])?,
                        address(cards.direct_lights[1])?,
                    ],
                    slots: &cards.direct_light_slots,
                },
                dump,
            )
            .map_err(|e| format!("Shade {count} surface tiles: {e}"))
    }

    /// Dispatch the indirect page list against the same immutable table version used by direct light.
    pub(super) fn light_radiosity(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipelines: &ray_tracing::FRadiosityPipelines,
        minimum_distance: f32,
        allocator: &mut render_core::render_graph_allocator::FRDGAllocator,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let Some(cards) = self
            .views
            .first()
            .and_then(Option::as_ref)
            .and_then(|view| view.card_capture.as_ref())
        else {
            return Ok(());
        };
        let [first, rows] = cards.tables[0];
        let [updates, words] = cards.lighting[0];
        let [tiles, scheduled] = cards.lighting[9];
        // A cleared atlas has no previous bounce for the first gather.
        let count = if cards.clear || !cards.radiosity.enabled {
            0
        } else {
            scheduled
        };
        if !rows.is_multiple_of(7) || !words.is_multiple_of(4) || count > words / 4 * 256 {
            return Err(format!(
                "Inconsistent radiosity page table: {count} tiles for {words} words"
            ));
        }
        let address = |value: usize| {
            u32::try_from(value).map_err(|e| format!("Radiosity table value {value}: {e}"))
        };
        let params = cards.radiosity;
        let [width, height] = cards.physical.size;
        let constants = render_target::FRadiosityTexelTraceParameters {
            page_data: address(
                first
                    .checked_add(rows)
                    .ok_or("Radiosity page offset overflow")?,
            )?,
            update_data: address(updates)?,
            card_tiles: address(tiles)?,
            probe_occlusion: params.probe_occlusion_word(),
            physical_size: width | (height << 16),
            sampling: params
                .sampling_word(address(count)?)
                .map_err(|e| format!("Pack radiosity lattice: {e}"))?,
            max_trace_distance: params.max_trace_distance,
            diffuse_color_boost: cards.diffuse_color_boost,
        };
        let ray = params.ray_constants(minimum_distance);
        let filter = params.filter_constants(pipelines.temporal);
        #[allow(unsafe_code)]
        // SAFETY: These disjoint ranges fit b6 and leave the eye history flag at word nine intact.
        unsafe {
            list.SetComputeRoot32BitConstants(14, 5, ray.as_ptr().cast(), 4);
            list.SetComputeRoot32BitConstants(14, 2, filter.as_ptr().cast(), 10);
        }
        cards
            .physical
            .update_radiosity(list, &pipelines.stages, &constants, allocator, dump)
            .map_err(|e| format!("Update {count} indirect card tiles: {e}"))
    }

    /// Bind the card tables to the scene allocation selected for this submission.
    pub(super) fn bind_card_tables(
        &self,
        device: &ID3D12Device,
        scene: &ID3D12Resource,
    ) -> Result<(), String> {
        if let Some(Some(view)) = self.views.first() {
            let ranges = view.card_capture.as_ref().map_or([[0; 2]; 5], |c| c.tables);
            view.textures
                .set_card_tables(device, scene, ranges)
                .map_err(|e| format!("Bind Lumen card tables: {e}"))?;
        }
        Ok(())
    }

    /// Report the number of local shadow views and the subset reused without rendering.
    pub(super) fn shadow_stats(&self) -> (usize, usize) {
        let Some(Some(view)) = self.views.first() else {
            return (0, 0);
        };
        let faces = view.shadows.projections.len();
        (
            faces,
            view.cached_shadows.iter().filter(|&&hit| hit).count(),
        )
    }

    /// Render dirty shadow maps before binding the ordinary camera targets.
    pub(super) fn render_shadow_depths(
        &self,
        list: &ID3D12GraphicsCommandList,
    ) -> Result<(), String> {
        let Some(Some(view)) = self.views.first() else {
            return Ok(());
        };
        if view.cached_shadows.iter().all(|&hit| hit) {
            return Ok(());
        }
        let shared = self.shared.as_ref().ok_or("No shadow material bindings")?;
        view.stream.bind(list);
        Self::record_shadows(list, view, &shared.srv).map_err(|e| format!("Local shadows: {e}"))
    }

    /// Submit opaque and masked sections under a common reversed-Z depth test.
    pub(super) fn record_deferred(
        &self,
        list: &ID3D12GraphicsCommandList,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let view = self
            .views
            .first()
            .and_then(Option::as_ref)
            .ok_or("Missing primary GBuffer")?;
        let shared = self.shared.as_ref().ok_or("Missing BasePass resources")?;
        if view.sections.iter().any(|s| s.pipeline.is_none()) {
            return Err("Missing MRT shader".into());
        }
        if let Some(cards) = &view.card_capture {
            let pipeline = self
                .card_copy
                .as_ref()
                .ok_or("Missing native card copy stages")?;
            cards
                .record(list, view, &shared.srv, dump, pipeline)
                .map_err(|e| format!("Render Lumen cards: {e}"))?;
        }
        view.stream.bind(list);
        dump.begin("Scene/BasePass", &["Scene"]);
        view.textures.bind_deferred(list);
        self.draw_sections(list, view, 0, &shared.srv, &self.geometry[0]);
        dump.end();
        let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let textures = &view.textures;
        for (name, index) in [
            "GBufferA",
            "GBufferB",
            "GBufferC",
            "Emissive",
            "GBufferD",
            "PrimitiveId",
        ]
        .into_iter()
        .zip(FSceneTextures::DEFERRED)
        {
            dump.texture(name, &textures.images[index], rt)
                .map_err(|e| format!("Dump {name}: {e}"))?;
        }
        dump.texture(
            "SceneDepth",
            &textures.depth,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
        )
        .map_err(|e| format!("Dump depth: {e}"))?;
        if !view.decals.is_empty() {
            dump.begin("Scene/DeferredDecals", &["SceneDepth", "PrimitiveId"]);
            view.textures.bind_decals(list);
            Self::draw_decals(list, view, shared);
            view.textures.finish_decals(list);
            dump.end();
        }
        view.textures.begin_editor_depth(list);
        self.editor
            .record(list, textures, &shared.srv, &view.transform, dump)
            .map_err(|e| format!("Render editor primitives: {e}"))?;
        view.textures.end_editor_depth(list);
        dump.texture("EditorPrimitiveColor", &textures.images[3], rt)
            .map_err(|e| format!("Dump editor primitives: {e}"))?;
        dump.begin("Scene/SelectionDepth", &[]);
        view.textures.bind_selection(list);
        for (index, section) in view.sections.iter().enumerate() {
            if let Some(pso) = &section.selection {
                view.bind_section(list, index);
                Self::draw_material(list, view, section, pso, &shared.srv);
            }
        }
        dump.end();
        dump.begin("Scene/CustomDepth", &[]);
        view.textures.bind_custom_depth(list);
        for (index, section) in view.sections.iter().enumerate() {
            if let Some((stencil, modes)) = &section.custom_depth {
                view.bind_section(list, index);
                Self::draw_custom_depth_section(list, view, section, *stencil, modes, &shared.srv)?;
            }
        }
        view.textures.finish_custom_depth(list, true);
        dump.end();
        dump.texture(
            "EditorPrimitivesDepth",
            &textures.editor_depth,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        )
        .map_err(|e| format!("Dump selection: {e}"))?;
        Ok(())
    }

    /// Submit all stencil-tagged spans of one primitive section into D24S8 CustomDepth.
    fn draw_custom_depth_section(
        list: &ID3D12GraphicsCommandList,
        view: &FPassView,
        section: &FSection,
        stencil: u8,
        modes: &[Option<Box<FMaterialPipeline>>; 3],
        white: &ID3D12DescriptorHeap,
    ) -> Result<(), String> {
        for span in &section.spans {
            let pso = modes[span.cull_mode as usize]
                .as_deref()
                .ok_or("Missing CustomDepth cull mode PSO")?;
            let binding = pso.heap.as_ref().unwrap_or(white);
            #[allow(unsafe_code)]
            // SAFETY: Pipeline, stencil reference, constant buffers, and index range remain live.
            unsafe {
                list.SetGraphicsRootSignature(&pso.root);
                if let Some(buffer) = &pso.uniforms {
                    buffer.bind(list);
                }
                Self::constants(list, &view.transform, section.wpo_constants(view), None);
                list.SetPipelineState(&pso.state);
                list.OMSetStencilRef(u32::from(stencil));
                list.SetGraphicsRoot32BitConstants(2, 25, view.camera.as_ptr().cast(), 0);
                list.SetGraphicsRoot32BitConstant(2, span.facing.determinant().to_bits(), 25);
                list.SetDescriptorHeaps(&[Some(binding.clone())]);
                list.SetGraphicsRootDescriptorTable(
                    1,
                    binding.GetGPUDescriptorHandleForHeapStart(),
                );
                list.DrawIndexedInstanced(
                    span.indices.end - span.indices.start,
                    1,
                    span.indices.start,
                    0,
                    0,
                );
            }
        }
        Ok(())
    }

    /// Rasterize deferred translucency and modulation after fog resolves SceneColor.
    pub(super) fn record_translucency(
        &self,
        list: &ID3D12GraphicsCommandList,
        scene_color: Option<&ID3D12Resource>,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let view = self
            .views
            .first()
            .and_then(Option::as_ref)
            .ok_or("Missing primary GBuffer")?;
        let shared = self.shared.as_ref().ok_or("Missing BasePass resources")?;
        if let Some(scene) = scene_color {
            FD3D12DynamicRHI::transition(
                list,
                scene,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            );
        }
        view.stream.bind(list);
        dump.begin("Scene/Translucency", &["SceneDepth"]);
        view.textures.bind_translucency(list);
        for &(index, _) in &view.translucent {
            view.bind_section(list, index);
            let section = &view.sections[index];
            let pso = section
                .pipeline
                .as_ref()
                .ok_or("Missing translucent material PSO")?;
            Self::draw_material(list, view, section, pso, &shared.srv);
        }
        dump.end();
        let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
        dump.texture("Translucency", &view.textures.images[6], rt)
            .map_err(|e| format!("Dump translucency: {e}"))?;
        dump.begin("Scene/TranslucencyModulate", &["SceneDepth"]);
        view.textures.bind_modulation(list);
        for &index in &view.modulation {
            view.bind_section(list, index);
            let section = &view.sections[index];
            let pso = section
                .pipeline
                .as_ref()
                .ok_or("Missing modulation material PSO")?;
            Self::draw_material(list, view, section, pso, &shared.srv);
        }
        dump.end();
        dump.texture(
            "TranslucencyModulate",
            &view.textures.images[FSceneTextures::MODULATION],
            rt,
        )
        .map_err(|e| format!("Dump modulation: {e}"))?;
        view.textures.finish_translucency(list);
        if let Some(scene) = scene_color {
            FD3D12DynamicRHI::transition(
                list,
                scene,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
        }
        Ok(())
    }

    /// Submit light-space draws independently of the primary camera's visible spans.
    fn record_shadows(
        list: &ID3D12GraphicsCommandList,
        view: &FPassView,
        white: &ID3D12DescriptorHeap,
    ) -> Result<(), String> {
        if view.shadows.projections.is_empty() {
            return Ok(());
        }
        let atlas = view
            .textures
            .shadow
            .as_ref()
            .ok_or("No local shadow target")?;
        atlas.begin(list);
        for (face, &cached) in view.shadows.projections.iter().zip(&view.cached_shadows) {
            if cached {
                continue;
            }
            atlas
                .viewport(list, face.rect)
                .map_err(|e| format!("Light {} viewport: {e}", face.light))?;
            let camera = Self::shadow_camera(face, &view.camera);
            let mut dynamic = false;
            view.stream.bind(list);
            for command in &face.draws {
                if dynamic != (command.section >= view.boundary()) {
                    view.bind_section(list, command.section);
                    dynamic = !dynamic;
                }
                let section = view
                    .sections
                    .get(command.section)
                    .ok_or("Missing caster section")?;
                let pso = section.shadow[command.cull_mode as usize]
                    .as_deref()
                    .ok_or_else(|| {
                        format!(
                            "Missing {:?} caster pipeline for section {}",
                            command.cull_mode, command.section
                        )
                    })?;
                let binding = pso.heap.as_ref().unwrap_or(white);
                #[allow(unsafe_code)]
                // SAFETY: Each projection retains its root signature, constants and material SRV table.
                unsafe {
                    list.SetGraphicsRootSignature(&pso.root);
                    if let Some(buffer) = &pso.uniforms {
                        buffer.bind(list)
                    }
                    Self::constants(list, &face.transform, section.wpo_constants(view), None);
                    list.SetPipelineState(&pso.state);
                    list.SetGraphicsRoot32BitConstants(2, 25, camera.as_ptr().cast(), 0);
                    list.SetDescriptorHeaps(&[Some(binding.clone())]);
                    list.SetGraphicsRootDescriptorTable(
                        1,
                        binding.GetGPUDescriptorHandleForHeapStart(),
                    );
                }
                for span in &command.spans {
                    if span.is_empty()
                        || span.start < section.first
                        || span.end > section.first + section.count
                        || !span.start.is_multiple_of(3)
                        || !span.end.is_multiple_of(3)
                    {
                        return Err(format!("Invalid shadow draw {span:?}"));
                    }
                    #[allow(unsafe_code)]
                    // SAFETY: Each complete triangle span was checked against its validated index range.
                    unsafe {
                        list.DrawIndexedInstanced(span.end - span.start, 1, span.start, 0, 0)
                    };
                }
            }
        }
        Ok(())
    }

    /// Reconstruct world-space material inputs from an atlas-relative shadow sample.
    fn shadow_camera(face: &rhi::FRHIProjectedShadow, primary: &[f32; 25]) -> [f32; 25] {
        let mut camera = [0.; 25];
        let [x, y, size] = face.rect.map(|n| n as f32);
        let [right, up, forward] = face.axes;
        camera[..3].copy_from_slice(&face.origin);
        camera[3] = primary[3];
        camera[4..7].copy_from_slice(&forward);
        camera[7] = primary[7];
        let scale = 2. / (size * face.scale);
        if let Some(cascade) = face.cascade {
            for i in 0..3 {
                let dx = right[i] * scale;
                let dy = -up[i] * scale;
                camera[8 + i] = dx;
                camera[12 + i] = dy;
                camera[16 + i] = -forward[i] * cascade.depth_span;
                camera[20 + i] = forward[i] * cascade.depth_span * 0.5
                    - (x + size * 0.5) * dx
                    - (y + size * 0.5) * dy;
            }
            camera[23] = 1.;
            return camera;
        }
        for i in 0..3 {
            let dx = right[i] * scale;
            let dy = -up[i] * scale;
            camera[8 + i] = dx;
            camera[12 + i] = dy;
            camera[20 + i] = forward[i] - (x + size * 0.5) * dx - (y + size * 0.5) * dy;
        }
        camera[19] = face.near.recip();
        camera
    }

    /// Bind the graph-specific SRVs and draw a range from the shared geometry stream.
    fn draw_material(
        list: &ID3D12GraphicsCommandList,
        view: &FPassView,
        section: &FSection,
        pso: &FMaterialPipeline,
        white: &ID3D12DescriptorHeap,
    ) {
        let binding = pso.heap.as_ref().unwrap_or(white);
        #[allow(unsafe_code)]
        // SAFETY: The preparation pass validates each section range and retains its material table.
        unsafe {
            list.SetGraphicsRootSignature(&pso.root);
            if let Some(buffer) = &pso.uniforms {
                buffer.bind(list)
            }
            Self::constants(list, &view.transform, section.wpo_constants(view), None);
            list.SetPipelineState(&pso.state);
            list.SetGraphicsRoot32BitConstants(2, 25, view.camera.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstant(2, section.facing().determinant().to_bits(), 25);
            list.SetDescriptorHeaps(&[Some(binding.clone())]);
            list.SetGraphicsRootDescriptorTable(1, binding.GetGPUDescriptorHandleForHeapStart());
            section.draw(list, pso.raster_mode.is_none());
        }
    }

    /// Submit every active pane before the scene composite reads its output.
    pub(super) fn record(&self, list: &ID3D12GraphicsCommandList) -> Result<(), String> {
        for (i, view) in self.views.iter().enumerate() {
            if let Some(view) = view
                && !matches!(view.channel, EGBufferChannel::Deferred)
            {
                self.record_view(list, view)
                    .map_err(|e| format!("Record pane {i}: {e}"))?
            }
        }
        Ok(())
    }

    /// Rasterize the requested attachment and resolve the selected channel into this pane.
    fn record_view(
        &self,
        list: &ID3D12GraphicsCommandList,
        view: &FPassView,
    ) -> Result<(), String> {
        let textures = &view.textures;
        let stream = &view.stream;
        let shared = self.shared.as_ref().ok_or("GBuffer material missing")?;
        stream.bind(list);
        {
            let i = view.channel.attachment();
            let pso = &self.geometry[i];
            textures.bind(list, i);
            self.draw_sections(list, view, i, &shared.srv, pso);
        }
        #[allow(unsafe_code)]
        // SAFETY: The point-sampled resolve PSOs use this signature and rebind every root parameter.
        unsafe {
            list.SetGraphicsRootSignature(&self.root)
        }
        let identity = std::array::from_fn(|row| std::array::from_fn(|col| f32::from(row == col)));
        let input = match view.channel {
            EGBufferChannel::WorldNormal => 0,
            EGBufferChannel::BaseColor => 2,
            channel => {
                let component = match channel {
                    EGBufferChannel::Metallic => 0,
                    EGBufferChannel::Specular => 1,
                    EGBufferChannel::MaterialAO => 3,
                    _ => 2,
                };
                textures.bind(list, 3);
                #[allow(unsafe_code)]
                // SAFETY: The scalar conversion binds the dedicated sRGB render target.
                unsafe {
                    list.SetPipelineState(&self.scalar);
                }
                Self::constants(list, &identity, None, Some(component));
                textures.sample(list, channel.attachment(), &shared.quad);
                3
            }
        };
        textures.color.begin(list);
        #[allow(unsafe_code)]
        // SAFETY: The resolve quad writes into the bound half-float color surface.
        unsafe {
            list.SetPipelineState(&self.resolve);
        }
        Self::constants(list, &identity, None, None);
        textures.sample(list, input, &shared.quad);
        textures.color.finish(list);
        Ok(())
    }
}
