use application_core::FWindowsWindow;
use render_core::shader::FShaderMap;
use rhi::{FDynamicRHI, FRHIFrame};
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dxgi::{Common::*, *};
use windows::Win32::Graphics::{Direct3D::*, Direct3D12::*};
use windows::Win32::System::Threading::*;
use windows::core::Interface;

#[path = "D3D12Adapter.rs"]
mod adapter;
pub use adapter::FD3D12AdapterDesc;
#[path = "D3D12Buffer.rs"]
mod buffer;
use buffer::FD3D12Buffer;
#[path = "D3D12BasePass.rs"]
mod base_pass;
#[path = "D3D12Bloom.rs"]
mod bloom;
#[path = "D3D12Commands.rs"]
mod commands;
#[path = "D3D12DumpGPU.rs"]
mod dump_gpu;
#[path = "D3D12EditorPrimitives.rs"]
mod editor_primitives;
#[path = "D3D12EyeAdaptation.rs"]
mod eye_adaptation;
#[path = "D3D12LumenScreenProbeGatherTemporal.rs"]
mod gather_temporal;
#[path = "D3D12HitProxy.rs"]
mod hit_proxy;
#[path = "D3D12HZB.rs"]
mod hzb;
#[path = "D3D12MeshPreview.rs"]
mod mesh_preview;
#[path = "D3D12TexturePreview.rs"]
mod preview;
#[path = "D3D12Query.rs"]
mod query;
#[path = "D3D12LumenRadianceCache.rs"]
mod radiance_cache;
#[path = "D3D12RayTracing.rs"]
mod ray_tracing;
#[path = "D3D12LumenReflections.rs"]
mod reflections;
#[path = "D3D12LumenScreenProbeGather.rs"]
mod screen_probe;
#[path = "D3D12LumenScreenTracing.rs"]
mod screen_tracing;
#[path = "D3D12UniformBuffer.rs"]
mod uniform_buffer;
#[path = "D3D12VolumetricFog.rs"]
mod volumetric_fog;
use screen_probe::FScreenProbeAtlas;
#[path = "D3D12RenderTarget.rs"]
mod render_target;
#[path = "D3D12Resolve.rs"]
mod resolve;
#[path = "D3D12ShaderResourceView.rs"]
mod shader_resource_view;
#[path = "D3D12ShadowDepth.rs"]
mod shadow_depth;
#[path = "D3D12SimpleElements.rs"]
mod simple;
#[path = "D3D12Texture.rs"]
mod texture;
#[path = "D3D12TextureCopy.rs"]
mod texture_copy;
#[path = "D3D12TextureTransfer.rs"]
mod transfer;
#[path = "D3D12VertexBuffer.rs"]
mod vertex_buffer;
#[path = "D3D12Wireframe.rs"]
mod wireframe;
pub use rhi::{FRHICopyTextureInfo, FRHITextureDesc, FUpdateTextureRegion2D};
pub use texture::FD3D12Texture;
#[path = "D3D12UAV.rs"]
mod uav;
use texture::Presentation;
#[path = "D3D12Viewport.rs"]
mod viewport;

struct FPrimaryViewState {
    near_clip: Option<f32>,
    deferred: bool,
    rect: [u32; 6],
    probes: bool,
    probe_filter: rhi::FRHIProbeFilter,
    probe_primitives: usize,
    probe_budget: u32,
    radiance_cache: rhi::FRHIRadianceCacheParameters,
    probe_resolution: rhi::ERHIProbeResolution,
    reflections: Option<rhi::FRHIReflectionParameters>,
    exposure: Option<rhi::FRHIEyeAdaptationParameters>,
    fog: Option<rhi::FRHIFogParameters>,
}

pub struct FD3D12DynamicRHI {
    pub adapter: FD3D12AdapterDesc,
    dump_path: Option<std::path::PathBuf>,
    sample_histories: bool,
    last_histories: Option<render_core::dump_gpu::FTemporalHistorySample>,
    profile_gpu: bool,
    graph_allocator: render_core::render_graph_allocator::FRDGAllocator,
    exposure_allocator: render_core::render_graph_allocator::FRDGAllocator,
    query_heap: Option<query::FD3D12QueryHeap>,
    timings: Option<rhi::FGPUTimings>,
    previous: Option<FPrimaryViewState>,
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    chain: Presentation,
    pipeline: ID3D12PipelineState,
    primary_pipeline: ID3D12PipelineState,
    deferred_root: ID3D12RootSignature,
    ray_tracing: Option<ray_tracing::FRayTracingPipeline>,
    deferred_pipeline: ID3D12PipelineState,
    sky_view_pipeline: Option<ID3D12PipelineState>,
    optical_pipelines: Option<[ID3D12PipelineState; 2]>,
    radiance_cache: radiance_cache::FRadianceCache,
    screen_history: screen_tracing::FScreenTraceHistory,
    gather_temporal: gather_temporal::FScreenProbeGatherTemporalState,
    deferred_probe_pipeline: ID3D12PipelineState,
    depth_hierarchy: hzb::FHierarchicalZBuffer,
    reflections: reflections::FReflectionPass,
    eye: eye_adaptation::FEyeAdaptationPass,
    fog: volumetric_fog::FVolumetricFogPass,
    probe_pipeline: ID3D12PipelineState,
    filter_pipeline: ID3D12PipelineState,
    deferred_filter_pipeline: ID3D12PipelineState,
    probes: Option<([ID3D12Resource; 3], usize)>,
    probe_filter_scratch: Option<(ID3D12Resource, usize)>,
    probe_history: Option<rhi::FRHIProbeHistory>,
    view_frame_index: u32,

    temporal_update: bool,
    probe_resolution: rhi::ERHIProbeResolution,
    primary: Option<(ID3D12Resource, usize)>,
    preview: Option<preview::FTexturePreview>,
    mesh_preview: Option<mesh_preview::FMeshPreview>,
    wireframe: Option<wireframe::FWireframePass>,
    preintegrated_gf: Option<FD3D12Texture>,
    ggx_ltc_mat: Option<FD3D12Texture>,
    ggx_ltc_amp: Option<FD3D12Texture>,
    ies_atlas: Option<(u64, FD3D12Texture, u32)>,
    color_grading_lut: Option<(u64, FD3D12Texture, bool)>,
    bloom_dirt_mask: Option<(u64, FD3D12Texture, bool)>,
    lens_flare_bokeh: Option<(u64, FD3D12Texture, bool)>,
    bokeh_fallback: Option<FD3D12Texture>,
    ambient_cubemaps: Vec<(u64, FD3D12Texture)>,
    atmosphere_luts: [Option<texture::FAtmosphereLut>; 2],
    blue_noise: Option<FD3D12Texture>,
    base_pass: Option<base_pass::FBasePass>,
    hit_proxy: Option<hit_proxy::FHitProxyPipeline>,
    texture_copy: Option<texture_copy::FTextureCopy>,
    structured_clear: Option<uav::FStructuredClear>,
    visibility_clear: Option<ID3D12PipelineState>,
    root: ID3D12RootSignature,
    rtv: ID3D12DescriptorHeap,
    fence: ID3D12Fence,
    serial: u64,
    size: (u32, u32),
    uploads: [Option<FD3D12Buffer>; 2],
}

impl FD3D12DynamicRHI {
    /// Open a hardware D3D12 device and a two-buffer flip-model swap chain.
    pub fn new(window: &FWindowsWindow, shaders: &FShaderMap) -> Result<Self, String> {
        let size = window
            .size()
            .map_err(|e| format!("Missing swap-chain size: {e}"))?;
        Self::create(Some(window), size, shaders).map_err(|e| format!("Window device: {e}"))
    }

    /// Use the standard graphics queue without requiring an interactive desktop.
    pub fn offscreen(size: (u32, u32), shaders: &FShaderMap) -> Result<Self, String> {
        Self::create(None, size, shaders).map_err(|e| format!("Offscreen device: {e}"))
    }

    /// Build shared command and shader state for both presentation targets.
    fn create(
        window: Option<&FWindowsWindow>,
        size: (u32, u32),
        shaders: &FShaderMap,
    ) -> Result<Self, String> {
        #[allow(unsafe_code)]
        // SAFETY: DXGI returns an owned factory with no external descriptor lifetime.
        let factory: IDXGIFactory4 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }
            .map_err(|e| format!("DXGI factory failed: {e}"))?;
        let (adapter, device) =
            FD3D12AdapterDesc::select(&factory).map_err(|e| format!("Select D3D12 device: {e}"))?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0,
            Height: size.1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: All descriptors live through their calls and the window owns the HWND.
        let (queue, chain, rtv, fence) = unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
                .map_err(|e| format!("Direct queue failed: {e}"))?;
            let chain = if let Some(window) = window {
                Presentation::Window(
                    factory
                        .CreateSwapChainForHwnd(&queue, window.handle(), &desc, None, None)
                        .map_err(|e| format!("Swap chain failed: {e}"))?
                        .cast()
                        .map_err(|e| format!("Missing IDXGISwapChain3: {e}"))?,
                )
            } else {
                Presentation::offscreen(&device, size)
                    .map_err(|e| format!("Offscreen target: {e}"))?
            };
            let heap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                    NumDescriptors: 1,
                    ..Default::default()
                })
                .map_err(|e| format!("RTV heap failed: {e}"))?;
            let fence = device
                .CreateFence(0, D3D12_FENCE_FLAG_NONE)
                .map_err(|e| format!("Frame fence failed: {e}"))?;
            (queue, chain, heap, fence)
        };
        #[allow(unsafe_code)]
        // SAFETY: The DXIL slice remains immutable through root-signature extraction.
        let root: ID3D12RootSignature = unsafe { device.CreateRootSignature(0, &shaders.pixel) }
            .map_err(|e| format!("Root signature creation failed: {e}"))?;
        let pipeline = Self::pipeline(&device, &root, &shaders.vertex, &shaders.pixel)
            .map_err(|e| format!("Scene PSO failed: {e}"))?;
        let make_compute = |code: &[u8]| uav::compute_pso(&device, &root, code);
        let filter_pipeline =
            make_compute(&shaders.filter).map_err(|e| format!("Probe filter PSO failed: {e}"))?;
        let probe_pipeline =
            make_compute(&shaders.probes).map_err(|e| format!("Screen probe PSO failed: {e}"))?;
        let primary_pipeline =
            make_compute(&shaders.compute).map_err(|e| format!("Primary scene PSO failed: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: The deferred DXIL container embeds the scene signature extended by the scene texture table.
        let deferred_root = unsafe { device.CreateRootSignature(0, &shaders.deferred) }
            .map_err(|e| format!("Deferred root: {e}"))?;
        let ray_tracing = ray_tracing::FRayTracingPipeline::new(
            &device,
            &deferred_root,
            shaders,
            adapter.ray_tracing_tier,
        )
        .map_err(|e| format!("Create DXR pipelines: {e}"))?;
        let fog = volumetric_fog::FVolumetricFogPass::new(&device, &deferred_root, shaders)
            .map_err(|e| format!("Fog pipelines: {e}"))?;
        let eye = eye_adaptation::FEyeAdaptationPass::new(&device, &deferred_root, shaders)
            .map_err(|e| format!("Exposure pipelines: {e}"))?;
        let reflections = reflections::FReflectionPass::new(&device, &deferred_root, shaders)
            .map_err(|e| format!("Reflection pipeline: {e}"))?;
        let radiance_cache = radiance_cache::FRadianceCache::new(&device, &deferred_root, shaders)
            .map_err(|e| format!("Radiance cache pipeline: {e}"))?;
        let screen_history =
            screen_tracing::FScreenTraceHistory::new(&device, &deferred_root, shaders)
                .map_err(|e| format!("Create screen trace history: {e}"))?;
        let gather_temporal =
            gather_temporal::FScreenProbeGatherTemporalState::new(&device, &deferred_root, shaders)
                .map_err(|e| format!("Create gather temporal state: {e}"))?;
        let depth_hierarchy = hzb::FHierarchicalZBuffer::new(&device, &deferred_root, &shaders.hzb)
            .map_err(|e| format!("Depth hierarchy: {e}"))?;
        let deferred_filter_pipeline =
            uav::compute_pso(&device, &deferred_root, &shaders.deferred_filter)
                .map_err(|e| format!("Deferred probe filter PSO failed: {e}"))?;
        let deferred_probe_pipeline =
            uav::compute_pso(&device, &deferred_root, &shaders.deferred_probes)
                .map_err(|e| format!("Deferred probe pipeline: {e}"))?;
        let optical_pipelines = shaders
            .atmosphere_luts
            .as_ref()
            .map(|codes| -> Result<_, String> {
                let transmission = uav::compute_pso(&device, &deferred_root, &codes[0])
                    .map_err(|e| format!("Create transmittance pipeline: {e}"))?;
                let multiple = uav::compute_pso(&device, &deferred_root, &codes[1])
                    .map_err(|e| format!("Create multiple scattering pipeline: {e}"))?;
                Ok([transmission, multiple])
            })
            .transpose()
            .map_err(|e| format!("Prepare atmosphere optical passes: {e}"))?;
        let sky_view_pipeline = shaders
            .sky_view_lut
            .as_ref()
            .map(|code| uav::compute_pso(&device, &deferred_root, code))
            .transpose()
            .map_err(|e| format!("Create atmosphere view pipeline: {e}"))?;
        let deferred_pipeline = uav::compute_pso(&device, &deferred_root, &shaders.deferred)
            .map_err(|e| format!("Deferred lighting pipeline: {e}"))?;
        let base_pass = shaders
            .color_mask
            .as_deref()
            .zip(shaders.hit_proxy.as_ref())
            .map(|(pixel, stages)| {
                base_pass::FBasePass::new(
                    &device,
                    &stages[0],
                    pixel,
                    &stages[1],
                    shaders.card_copy.as_ref(),
                    shaders.fxaa.as_ref(),
                )
            })
            .transpose()
            .map_err(|e| format!("GBuffer PSOs: {e}"))?;
        let wireframe = shaders
            .color_mask
            .as_deref()
            .zip(shaders.hit_proxy.as_ref())
            .map(|(pixel, stages)| wireframe::FWireframePass::new(&device, &stages[0], pixel))
            .transpose()
            .map_err(|e| format!("Wireframe PSO: {e}"))?;
        let mesh_preview = shaders
            .color_mask
            .as_deref()
            .zip(shaders.hit_proxy.as_ref())
            .map(|(pixel, stages)| {
                mesh_preview::FMeshPreview::new(
                    &device,
                    &stages[0],
                    pixel,
                    shaders.masked.as_deref(),
                    shaders.particle_fade.as_deref(),
                )
            })
            .transpose()
            .map_err(|e| format!("Skeletal preview pipeline: {e}"))?;
        let preview = shaders
            .color_mask
            .as_deref()
            .zip(shaders.hit_proxy.as_ref())
            .map(|(pixel, stages)| preview::FTexturePreview::new(&device, &stages[0], pixel))
            .transpose()
            .map_err(|e| format!("Texture preview PSO: {e}"))?;
        let hit_proxy = shaders
            .hit_proxy
            .as_ref()
            .map(|code| hit_proxy::FHitProxyPipeline::new(&device, code))
            .transpose()
            .map_err(|e| format!("Hit proxy PSO: {e}"))?;
        let texture_copy = shaders
            .copy_texture_2d
            .as_deref()
            .map(|code| texture_copy::FTextureCopy::new(&device, code))
            .transpose()
            .map_err(|e| format!("Texture copy PSO: {e}"))?;
        let structured_clear = shaders
            .clear_structured
            .as_ref()
            .map(|code| uav::FStructuredClear::new(&device, code))
            .transpose()
            .map_err(|e| format!("Structured clear PSO: {e}"))?;
        let visibility_clear = shaders
            .visibility_clear
            .as_ref()
            .map(|code| Self::pipeline(&device, &root, &shaders.vertex, code))
            .transpose()
            .map_err(|e| format!("Visibility clear PSO failed: {e}"))?;
        Ok(Self {
            adapter,
            device,
            queue,
            chain,
            rtv,
            fence,
            root,
            pipeline,
            primary_pipeline,
            deferred_root,
            ray_tracing,
            deferred_pipeline,
            sky_view_pipeline,
            optical_pipelines,
            radiance_cache,
            screen_history,
            gather_temporal,
            deferred_probe_pipeline,
            depth_hierarchy,
            reflections,
            eye,
            fog,
            probe_pipeline,
            filter_pipeline,
            deferred_filter_pipeline,
            probes: None,
            probe_filter_scratch: None,
            probe_history: None,
            view_frame_index: 0,

            temporal_update: false,
            probe_resolution: Default::default(),
            primary: None,
            dump_path: None,
            sample_histories: false,
            last_histories: None,
            profile_gpu: false,
            graph_allocator: Default::default(),
            exposure_allocator: Default::default(),
            query_heap: None,
            timings: None,
            previous: None,
            preview,
            mesh_preview,
            wireframe,
            preintegrated_gf: None,
            ggx_ltc_mat: None,
            ggx_ltc_amp: None,
            ies_atlas: None,
            color_grading_lut: None,
            bloom_dirt_mask: None,
            lens_flare_bokeh: None,
            bokeh_fallback: None,
            ambient_cubemaps: Vec::new(),
            atmosphere_luts: [None, None],
            blue_noise: None,
            base_pass,
            hit_proxy,
            texture_copy,
            structured_clear,
            visibility_clear,
            size,
            serial: 0,
            uploads: [None, None],
        })
    }

    /// Build a fullscreen PSO against the shared root signature.
    fn pipeline(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        vertex: &[u8],
        pixel: &[u8],
    ) -> Result<ID3D12PipelineState, String> {
        Self::graphics_pipeline(device, root, vertex, pixel, |_| {})
            .map_err(|e| format!("Fullscreen graphics pipeline: {e}"))
    }

    /// Apply pass-specific input, rasterizer and depth settings to a triangle pipeline.
    fn graphics_pipeline(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        vertex: &[u8],
        pixel: &[u8],
        configure: impl FnOnce(&mut D3D12_GRAPHICS_PIPELINE_STATE_DESC),
    ) -> Result<ID3D12PipelineState, String> {
        let bytecode = |data: &[u8]| D3D12_SHADER_BYTECODE {
            pShaderBytecode: data.as_ptr().cast(),
            BytecodeLength: data.len(),
        };
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: ManuallyDrop::new(Some(root.clone())),
            VS: bytecode(vertex),
            PS: bytecode(pixel),
            SampleMask: u32::MAX,
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        desc.RTVFormats[0] = DXGI_FORMAT_B8G8R8A8_UNORM;
        desc.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID;
        desc.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
        desc.RasterizerState.DepthClipEnable = TRUE;
        desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_ZERO,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_ZERO,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: 15,
            ..Default::default()
        };
        configure(&mut desc);
        #[allow(unsafe_code)]
        // SAFETY: Both bytecode slices and the cloned root remain alive until synchronous PSO creation returns.
        let result = unsafe { device.CreateGraphicsPipelineState(&desc) };
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        result.map_err(|e| {
            #[allow(unsafe_code)]
            // SAFETY: Valid live device queried immediately after PSO failure.
            let reason = unsafe { device.GetDeviceRemovedReason() };
            let notes = Self::recent_debug_messages(device);
            format!("Graphics pipeline creation failed: {e} (removed={reason:?}){notes}")
        })
    }

    /// Collect recent D3D12 debug info-queue messages when available for PSO or device failures.
    fn recent_debug_messages(device: &ID3D12Device) -> String {
        let Ok(queue) = device.cast::<ID3D12InfoQueue>() else {
            return String::new();
        };
        #[allow(unsafe_code)]
        // SAFETY: Valid info-queue interface owned by the live device.
        unsafe {
            let total = queue.GetNumStoredMessagesAllowedByRetrievalFilter();
            let first = total.saturating_sub(8);
            let mut out = String::new();
            for index in first..total {
                let mut len = 0usize;
                if queue.GetMessage(index, None, &mut len).is_err() || len == 0 {
                    continue;
                }
                let mut buf = vec![0u8; len];
                let msg = buf.as_mut_ptr().cast::<D3D12_MESSAGE>();
                if queue.GetMessage(index, Some(msg), &mut len).is_ok() {
                    let bytes = std::slice::from_raw_parts(
                        (*msg).pDescription,
                        (*msg).DescriptionByteLength,
                    );
                    let text = String::from_utf8_lossy(bytes)
                        .trim_end_matches('\0')
                        .to_owned();
                    out.push_str(" | ");
                    out.push_str(&text);
                }
            }
            out
        }
    }

    /// Allocate a buffer in the initial state appropriate to its heap.
    fn buffer(&self, bytes: usize, kind: D3D12_HEAP_TYPE) -> Result<ID3D12Resource, String> {
        self.allocate_buffer(bytes, kind, D3D12_RESOURCE_FLAG_NONE)
            .map_err(|e| format!("Allocate linear buffer: {e}"))
    }

    /// Select resource capabilities before committing a D3D12 buffer.
    fn allocate_buffer(
        &self,
        bytes: usize,
        kind: D3D12_HEAP_TYPE,
        flags: D3D12_RESOURCE_FLAGS,
    ) -> Result<ID3D12Resource, String> {
        let state = match kind {
            D3D12_HEAP_TYPE_READBACK => D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_HEAP_TYPE_UPLOAD => D3D12_RESOURCE_STATE_GENERIC_READ,
            D3D12_HEAP_TYPE_DEFAULT => D3D12_RESOURCE_STATE_COMMON,
            _ => return Err(format!("Unsupported D3D12 heap type {kind:?}")),
        };
        self.create_buffer_in_state(bytes, kind, flags, state)
            .map_err(|e| format!("Allocate buffer in {state:?}: {e}"))
    }

    /// Select permanent device-local states required by acceleration structures and scratch buffers.
    fn default_buffer_in_state(
        &self,
        bytes: usize,
        state: D3D12_RESOURCE_STATES,
    ) -> Result<ID3D12Resource, String> {
        self.create_buffer_in_state(
            bytes,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            state,
        )
        .map_err(|e| format!("Allocate ray tracing resource: {e}"))
    }

    /// Commit a buffer after selecting compatible heap, flags and initial state.
    fn create_buffer_in_state(
        &self,
        bytes: usize,
        kind: D3D12_HEAP_TYPE,
        flags: D3D12_RESOURCE_FLAGS,
        state: D3D12_RESOURCE_STATES,
    ) -> Result<ID3D12Resource, String> {
        Self::commit_buffer(&self.device, bytes, kind, flags, state)
            .map_err(|e| format!("Create committed buffer: {e}"))
    }

    /// Allocate on the specified device without borrowing mutable frame state.
    fn commit_buffer(
        device: &ID3D12Device,
        bytes: usize,
        kind: D3D12_HEAP_TYPE,
        flags: D3D12_RESOURCE_FLAGS,
        state: D3D12_RESOURCE_STATES,
    ) -> Result<ID3D12Resource, String> {
        let heap = D3D12_HEAP_PROPERTIES {
            Type: kind,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes as u64,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: flags,
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut out = None;
        #[allow(unsafe_code)]
        // SAFETY: The buffer descriptor and heap type agree with the initial state and the output is writable.
        unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                state,
                None,
                &mut out,
            )
        }
        .map_err(|e| format!("Failed to allocate {bytes} GPU bytes: {e}"))?;
        out.ok_or_else(|| "Null D3D12 resource".into())
    }

    /// Write checked ranges and release the CPU mapping before submission.
    fn upload(
        resource: &ID3D12Resource,
        bytes: &[u8],
        ranges: &[std::ops::Range<usize>],
    ) -> Result<(), String> {
        if ranges
            .iter()
            .any(|range| range.is_empty() || range.end > bytes.len())
        {
            return Err("Invalid upload range".into());
        }
        let writes: Vec<_> = ranges
            .iter()
            .map(|range| (range.start, &bytes[range.clone()]))
            .collect();
        Self::upload_regions(resource, &writes).map_err(|e| format!("Write buffer ranges: {e}"))
    }

    /// Validate the entire scatter list before mapping the shared upload heap once.
    fn upload_regions(resource: &ID3D12Resource, writes: &[(usize, &[u8])]) -> Result<(), String> {
        buffer::FUploadHeap::new(resource, writes)
            .validate()
            .map_err(|e| format!("Check upload: {e}"))?
            .commit()
            .map_err(|e| format!("Upload regions: {e}"))
    }
}
