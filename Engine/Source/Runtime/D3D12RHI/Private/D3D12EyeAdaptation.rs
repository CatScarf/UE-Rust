use super::*;
use render_core::render_graph_allocator::{FRDGAllocator, RenderThreadToken};
use render_core::render_graph_builder::FRDGBuilder;
use render_core::render_graph_definitions::{
    ERDGPassFlags as F, ERHIAccess as A, FRDGResourceHandle,
};
use render_core::render_graph_pass::FRDGPassContext;
use render_core::render_graph_resources::FRDGBufferDesc;
use rhi::FRHIEyeAdaptationParameters;

#[derive(Clone, Copy)]
enum EExposurePass {
    MotionBlur,
    PostProcessMaterials,
    Downsample,
    Clear,
    Scatter,
    Convert,
    Adapt,
    LensFlares,
    Bloom,
    CombineLuts,
    Tonemap,
    Fxaa,
    AuthoringOverlay,
    EditorDisplay,
    Upscale,
    Publish,
}

/// Captures per-frame exposure and post-processing pass configuration.
struct FExposurePlan {
    capacity: [usize; 2],
    display_extent: [u32; 2],
    filtered: bool,
    family_extent: [u32; 2],
    upscale: bool,
    motion_blur: bool,
    post_materials: bool,
    lens_flares: bool,
}

struct FExposureCommand {
    stage: EExposurePass,
    resources: [FRDGResourceHandle; 7],
    lut: FRDGResourceHandle,
    tonemap: FRDGResourceHandle,
    fxaa: FRDGResourceHandle,
    overlay: FRDGResourceHandle,
    composite: FRDGResourceHandle,
    family: FRDGResourceHandle,
}

impl FExposureCommand {
    /// Describe the direct-queue exposure chain and its persistent history imports.
    fn setup(graph: &mut FRDGBuilder<'_, Self>, plan: &FExposurePlan) -> Result<(), String> {
        let [full, half] = plan.capacity;
        let [width, height] = plan.display_extent;
        let filtered = plan.filtered;
        let family_extent = plan.family_extent;
        let upscale = plan.upscale;
        let raw = |bytes: usize| -> Result<FRDGBufferDesc, String> {
            let elements =
                u32::try_from(bytes / 4).map_err(|e| format!("Raw buffer size {bytes}: {e}"))?;
            Ok(FRDGBufferDesc {
                bytes_per_element: 4,
                elements,
            })
        };
        let scene = graph.register_external_buffer("SceneColor", raw(full)?, A::UAV_COMPUTE)?;
        let previous = graph.register_external_buffer(
            "PreviousEyeAdaptationBuffer",
            raw(FExposureBuffers::ALLOCATION_BYTES)?,
            A::SRV_COMPUTE,
        )?;
        let half_res = graph.create_buffer("PostProcessing.SceneColor.HalfRes", raw(half)?)?;
        let histogram = graph.create_buffer("Histogram.Scatter32", raw(64 * 8)?)?;
        let converted = graph.create_buffer(
            "Histogram",
            FRDGBufferDesc {
                bytes_per_element: 16,
                elements: 32,
            },
        )?;
        let next = graph.register_external_buffer(
            "EyeAdaptationBuffer",
            raw(FExposureBuffers::ALLOCATION_BYTES)?,
            A::UNKNOWN,
        )?;
        let motion_blur =
            graph.register_external_buffer("MotionBlurScratch", raw(full)?, A::UAV_COMPUTE)?;
        let resources = [
            scene,
            previous,
            half_res,
            histogram,
            converted,
            next,
            motion_blur,
        ]
        .map(|v| v.handle());
        let grading = graph.register_external_buffer(
            "ColorCorrectionParameters",
            raw(std::mem::size_of::<rhi::FRHIColorCorrectionParameters>())?,
            A::SRV_COMPUTE,
        )?;
        let lut = graph.register_external_texture(
            "CombineLUTs",
            rhi::FRHIColorGradingParameters::descriptor(),
            A::SRV_COMPUTE,
        )?;
        let display = render_core::render_graph_resources::FRDGTextureDesc {
            extent: [width, height, 1],
            mip_count: 1,
            array_size: 1,
            format: "PF_A2B10G10R10",
        };
        let tone = graph.register_external_texture("Tonemap", display, A::RTV)?;
        let fxaa = graph.register_external_texture("FXAA", display, A::RTV)?;
        let overlay = graph.register_external_texture(
            "Composite.AuthoringOverlay",
            render_core::render_graph_resources::FRDGTextureDesc {
                format: "PF_FloatRGBA",
                ..display
            },
            A::RTV,
        )?;
        let composite = graph.register_external_texture("Composite.Primitives", display, A::RTV)?;
        let family = graph.register_external_texture(
            "ViewFamilyTexture",
            render_core::render_graph_resources::FRDGTextureDesc {
                extent: [family_extent[0], family_extent[1], 1],
                ..display
            },
            A::RTV,
        )?;
        let command = |stage| Self {
            stage,
            resources,
            lut: lut.handle(),
            tonemap: tone.handle(),
            fxaa: fxaa.handle(),
            overlay: overlay.handle(),
            composite: composite.handle(),
            family: family.handle(),
        };
        if plan.motion_blur {
            graph.add_pass("MotionBlur", F::COMPUTE, |p| {
                p.buffer_srv(scene)?;
                p.buffer_uav(motion_blur, false)?;
                Ok(command(EExposurePass::MotionBlur))
            })?;
        }
        if plan.post_materials {
            graph.add_pass("PostProcessMaterials", F::COMPUTE, |p| {
                p.buffer_uav(scene, true)?;
                Ok(command(EExposurePass::PostProcessMaterials))
            })?;
        }
        graph.add_pass("Downsample/Bilinear", F::COMPUTE, |p| {
            p.buffer_srv(scene)?;
            p.buffer_srv(previous)?;
            p.buffer_uav(half_res, false)?;
            Ok(command(EExposurePass::Downsample))
        })?;
        graph.add_pass("HistogramClear", F::COMPUTE, |p| {
            p.buffer_uav(histogram, false)?;
            Ok(command(EExposurePass::Clear))
        })?;
        graph.add_pass("HistogramAtomic", F::COMPUTE, |p| {
            p.buffer_srv(half_res)?;
            p.buffer_srv(previous)?;
            p.buffer_uav(histogram, true)?;
            Ok(command(EExposurePass::Scatter))
        })?;
        graph.add_pass("HistogramConvert", F::COMPUTE, |p| {
            p.buffer_srv(histogram)?;
            p.buffer_srv(previous)?;
            p.buffer_uav(converted, false)?;
            Ok(command(EExposurePass::Convert))
        })?;
        graph.add_pass("EyeAdaptation", F::COMPUTE, |p| {
            p.buffer_srv(converted)?;
            p.buffer_srv(previous)?;
            p.buffer_uav(next, false)?;
            Ok(command(EExposurePass::Adapt))
        })?;
        let lens_flares = if plan.lens_flares {
            Some(graph.add_pass("LensFlares", F::COMPUTE, |p| {
                p.buffer_srv(half_res)?;
                Ok(command(EExposurePass::LensFlares))
            })?)
        } else {
            None
        };
        let bloom = graph.add_pass("Bloom", F::COMPUTE, |p| {
            p.buffer_srv(half_res)?;
            p.buffer_srv(next)?;
            Ok(command(EExposurePass::Bloom))
        })?;
        graph.add_pass("CombineLUTs", F::COMPUTE, |p| {
            p.buffer_srv(grading)?;
            p.uav(lut)?;
            Ok(command(EExposurePass::CombineLuts))
        })?;
        let tonemap = graph.add_pass("Tonemap", F::COMPUTE, |p| {
            p.uav(tone)?;
            p.srv(lut)?;
            p.buffer_srv(scene)?;
            p.buffer_srv(next)?;
            Ok(command(EExposurePass::Tonemap))
        })?;
        if let Some(lf) = lens_flares {
            graph
                .add_pass_dependency(lf, tonemap)
                .map_err(|e| format!("Bind lens flare output: {e}"))?;
        }
        graph
            .add_pass_dependency(bloom, tonemap)
            .map_err(|e| format!("Bind bloom output: {e}"))?;
        let source = if filtered {
            graph.add_pass("FXAA", F::RASTER, |p| {
                p.srv(tone)?;
                p.rtv(fxaa, false)?;
                Ok(command(EExposurePass::Fxaa))
            })?;
            fxaa
        } else {
            tone
        };
        graph.add_pass("ComposePrimitivesToOverlay", F::COMPUTE, |p| {
            p.uav(overlay)?;
            Ok(command(EExposurePass::AuthoringOverlay))
        })?;
        graph
            .add_pass(
                "CompositeAuthoringOverlay",
                F::COMPUTE | F::NEVER_CULL,
                |p| {
                    p.srv(source)?;
                    p.srv(overlay)?;
                    p.uav(composite)?;
                    Ok(command(EExposurePass::EditorDisplay))
                },
            )
            .map_err(|e| format!("Schedule editor display: {e}"))?;
        if upscale {
            graph.add_pass("Upscale", F::RASTER, |p| {
                p.srv(composite)?;
                p.rtv(family, false)?;
                Ok(command(EExposurePass::Upscale))
            })?;
            graph.add_pass("ViewFamilyToSlate", F::COPY | F::NEVER_CULL, |p| {
                p.copy_source(family)?;
                Ok(command(EExposurePass::Publish))
            })?;
        }
        Ok(())
    }

    /// Resolve graph transitions against the persistent physical buffer pool.
    fn transition(
        &self,
        context: &FRDGPassContext<'_>,
        list: &ID3D12GraphicsCommandList,
        buffers: &FExposureBuffers,
        textures: &render_target::FSceneTextures,
    ) -> Result<(), String> {
        let physical = [
            &buffers.scene,
            &buffers.history[0],
            &buffers.half_res,
            &buffers.histogram,
            &buffers.converted,
            &buffers.history[1],
            &buffers.motion_blur,
        ];
        for barrier in context.transitions {
            let texture = if barrier.resource == self.lut {
                Some(&textures.color_grading)
            } else if barrier.resource == self.tonemap {
                Some(&textures.tonemap)
            } else if barrier.resource == self.fxaa {
                Some(&textures.fxaa)
            } else if barrier.resource == self.overlay {
                Some(&textures.overlay)
            } else if barrier.resource == self.composite {
                Some(&textures.composite)
            } else if barrier.resource == self.family {
                Some(&textures.view_family)
            } else {
                None
            };
            if let Some(image) = texture {
                FD3D12DynamicRHI::compute_barrier(list, image, barrier)
                    .map_err(|e| format!("Transition {} surface: {e}", context.name))?;
                continue;
            }
            let index = self
                .resources
                .iter()
                .position(|id| *id == barrier.resource)
                .ok_or_else(|| format!("Unbound buffer in {}", context.name))?;
            FD3D12DynamicRHI::compute_barrier(list, physical[index], barrier)
                .map_err(|e| format!("Transition {}: {e}", context.name))?;
        }
        Ok(())
    }
}

#[repr(C, align(16))]
#[derive(
    Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters,
)]
struct FEyeAdaptationParameters {
    percentiles: [f32; 2],
    luminance: [f32; 2],
    log_range: [f32; 2],
    speed: [f32; 2],
    delta_seconds: f32,
    has_history: u32,
    apply_exposure: u32,
    force_target: u32,
}

struct FExposureBuffers {
    scene: ID3D12Resource,
    half_res: ID3D12Resource,
    motion_blur: ID3D12Resource,
    histogram: ID3D12Resource,
    converted: ID3D12Resource,
    history: [ID3D12Resource; 2],
    capacity: [usize; 2],
}

/// Calculate independent capacities for full and packed half-resolution scene pixels.
fn storage([width, height]: [u32; 2]) -> Result<[usize; 2], String> {
    let bytes = |w: u32, h: u32, stride: usize| {
        (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(stride))
    };
    let pixels = bytes(width, height, 8).ok_or("Exposure scene buffer overflow")?;
    let w = width.div_ceil(2);
    let h = height.div_ceil(2);

    let packed = bytes(w, h, 4)
        .and_then(|n| n.checked_next_multiple_of(8))
        .ok_or("Half-resolution buffer overflow")?;
    Ok([pixels, packed])
}

impl FExposureBuffers {
    const HISTORY_BYTES: usize = 40 + 32 * 16;
    const SKY_STATE_BYTES: usize = 8;
    const ALLOCATION_BYTES: usize = Self::HISTORY_BYTES + Self::SKY_STATE_BYTES;
    /// Size scene, scratch motion-blur, and half-resolution surfaces separately from exposure history.
    fn allocate_scene(
        rhi: &FD3D12DynamicRHI,
        capacity: [usize; 2],
    ) -> Result<(ID3D12Resource, ID3D12Resource, ID3D12Resource), String> {
        let allocate = |bytes| {
            rhi.allocate_buffer(
                bytes,
                D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            )
        };
        Ok((
            allocate(capacity[0]).map_err(|e| format!("Metering source: {e}"))?,
            allocate(capacity[1]).map_err(|e| format!("Half scene allocation: {e}"))?,
            allocate(capacity[0]).map_err(|e| format!("Motion blur allocation: {e}"))?,
        ))
    }

    /// Reserve distinct UAVs so exposure can consume the previous frame without a host readback.
    fn new(rhi: &FD3D12DynamicRHI, capacity: [usize; 2]) -> Result<Self, String> {
        let allocate = |bytes| {
            rhi.allocate_buffer(
                bytes,
                D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            )
        };
        let (scene, half_res, motion_blur) = Self::allocate_scene(rhi, capacity)
            .map_err(|e| format!("Allocate metering targets: {e}"))?;
        Ok(Self {
            scene,
            half_res,
            motion_blur,
            histogram: allocate(64 * 8).map_err(|e| format!("Histogram scatter storage: {e}"))?,
            converted: allocate(16 * 2 * 16)
                .map_err(|e| format!("Histogram reduction storage: {e}"))?,
            history: [
                allocate(Self::ALLOCATION_BYTES).map_err(|e| format!("Previous exposure: {e}"))?,
                allocate(Self::ALLOCATION_BYTES).map_err(|e| format!("Next exposure: {e}"))?,
            ],
            capacity,
        })
    }
}

/// Retain the sampled curve and its immutable upload for the lifetime of a view.
struct FExposureCompensationCurve {
    parameters: rhi::FRHIExposureCompensationCurve,
    upload: ID3D12Resource,
}

impl FExposureCompensationCurve {
    /// Construct a tightly packed R16F table with two samples per load.
    fn new(
        rhi: &FD3D12DynamicRHI,
        parameters: rhi::FRHIExposureCompensationCurve,
    ) -> Result<Self, String> {
        if !parameters.luminance_max.is_finite()
            || parameters.luminance_max <= 0.
            || !parameters.scale_bias.iter().all(|x| x.is_finite())
            || parameters.samples.iter().any(|&v| v >= 0x7c00)
        {
            return Err("Invalid exposure compensation table".into());
        }
        let bytes = parameters.samples.map(u16::to_le_bytes);
        let data = bytes.as_flattened();
        let upload = rhi
            .buffer(data.len(), D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate exposure curve: {e}"))?;
        FD3D12DynamicRHI::upload_regions(&upload, &[(0, data)])
            .map_err(|e| format!("Upload exposure curve: {e}"))?;
        Ok(Self { parameters, upload })
    }

    /// Keep a resident allocation across frames until the sampled curve changes.
    fn update(
        rhi: &mut FD3D12DynamicRHI,
        params: Option<rhi::FRHIExposureCompensationCurve>,
    ) -> Result<(), String> {
        if rhi.eye.curve.as_ref().map(|c| c.parameters) != params {
            rhi.eye.curve = params
                .map(|p| Self::new(rhi, p))
                .transpose()
                .map_err(|e| format!("Replace exposure curve: {e}"))?;
        }
        Ok(())
    }
}

/// Hold the six desktop permutations and the screen-pass root shared by their vertex stage.
struct FFXAAPass {
    root: ID3D12RootSignature,
    pipelines: Vec<ID3D12PipelineState>,
    upscale: ID3D12PipelineState,
}

impl FFXAAPass {
    /// Build the packed output pipelines only when the mounted library is present.
    fn new(
        device: &ID3D12Device,
        shaders: &render_core::shader::FFXAAShaderMap,
    ) -> Result<Self, String> {
        #[allow(unsafe_code)]
        // SAFETY: The vertex object contains the same serialized signature used by all pixel permutations.
        let root: ID3D12RootSignature = unsafe { device.CreateRootSignature(0, &shaders.vertex) }
            .map_err(|e| format!("Create FXAA signature: {e}"))?;
        let mut pipelines = Vec::with_capacity(rhi::EFXAAQuality::ALL.len());
        for quality in rhi::EFXAAQuality::ALL {
            let pixel = shaders
                .pixel
                .get(quality as usize)
                .ok_or_else(|| format!("Missing {quality:?} FXAA permutation"))?;
            let state = FD3D12DynamicRHI::graphics_pipeline(
                device,
                &root,
                &shaders.vertex,
                pixel,
                |desc| {
                    desc.RTVFormats[0] = DXGI_FORMAT_R10G10B10A2_UNORM;
                },
            )
            .map_err(|e| format!("Create {quality:?} FXAA pipeline: {e}"))?;
            pipelines.push(state);
        }
        let upscale = FD3D12DynamicRHI::graphics_pipeline(
            device,
            &root,
            &shaders.vertex,
            &shaders.upscale,
            |desc| {
                desc.RTVFormats[0] = DXGI_FORMAT_R10G10B10A2_UNORM;
            },
        )
        .map_err(|e| format!("Create upscale PSO: {e}"))?;
        Ok(Self {
            root,
            pipelines,
            upscale,
        })
    }

    /// Rasterize the active rectangle while leaving viewport padding outside the filter domain.
    fn draw(
        &self,
        list: &ID3D12GraphicsCommandList,
        textures: &render_target::FSceneTextures,
        quality: rhi::EFXAAQuality,
        extent: [u32; 2],
    ) -> Result<(), String> {
        use render_core::FShaderParameterStruct;
        let params = rhi::FFXAAParameters::new(extent, textures.display_extent)
            .map_err(|e| format!("Prepare FXAA viewport: {e}"))?;
        let pipeline = self
            .pipelines
            .get(quality as usize)
            .ok_or_else(|| format!("No FXAA state for {quality:?}"))?;
        self.screen_pass(
            list,
            pipeline,
            params.parameter_bytes(),
            textures.tonemap_view(),
            textures.fxaa_target(),
            extent,
        );
        Ok(())
    }

    /// Scale the post-composite texture at the secondary screen percentage.
    fn upscale(
        &self,
        list: &ID3D12GraphicsCommandList,
        textures: &render_target::FSceneTextures,
        extent: [u32; 2],
        settings: &FRHIEyeAdaptationParameters,
    ) -> Result<(), String> {
        use render_core::FShaderParameterStruct;
        let params = rhi::FUpscaleParameters::new(
            extent,
            textures.display_extent,
            textures.family_extent,
            settings.upscale_method,
            settings.upscale_softness,
        )
        .map_err(|e| format!("Map upscale rect: {e}"))?;
        self.screen_pass(
            list,
            &self.upscale,
            params.parameter_bytes(),
            textures.composite_view(),
            textures.family_target(),
            textures.family_extent,
        );
        Ok(())
    }

    /// Bind the shared screen triangle and draw into an isolated packed render target.
    fn screen_pass(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &ID3D12PipelineState,
        parameters: &[u8],
        view_handle: D3D12_GPU_DESCRIPTOR_HANDLE,
        target: D3D12_CPU_DESCRIPTOR_HANDLE,
        [w, h]: [u32; 2],
    ) {
        debug_assert_eq!(parameters.len(), 48);
        let view = D3D12_VIEWPORT {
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
        #[allow(unsafe_code)]
        // SAFETY: The graph holds the input as a shader resource and the output as the sole render target.
        unsafe {
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(pipeline);
            list.SetGraphicsRoot32BitConstants(0, 12, parameters.as_ptr().cast(), 0);
            list.SetGraphicsRootDescriptorTable(1, view_handle);
            list.RSSetViewports(&[view]);
            list.RSSetScissorRects(&[scissor]);
            list.OMSetRenderTargets(1, Some(&target), false, None);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.DrawInstanced(3, 1, 0, 0);
            list.OMSetRenderTargets(0, None, false, None);
        }
    }
}

/// Manage 1/8-res bokeh splatting and additive multi-layer burst composition for lens flares.
struct FLensFlarePass {
    root: ID3D12RootSignature,
    downsample: ID3D12PipelineState,
    blur: ID3D12PipelineState,
    composite: ID3D12PipelineState,
    extent: [u32; 2],
    rtv_stride: usize,
    downsampled: Option<ID3D12Resource>,
    blur_rt: Option<ID3D12Resource>,
    flare_rt: Option<ID3D12Resource>,
    rtv: Option<ID3D12DescriptorHeap>,
    blur_srv: Option<ID3D12DescriptorHeap>,
    comp_srv: Option<ID3D12DescriptorHeap>,
    bokeh_key: Option<(u64, bool)>,
}

impl FLensFlarePass {
    /// Build lens flare root signature and compute/additive graphics PSOs.
    fn new(
        device: &ID3D12Device,
        deferred_root: &ID3D12RootSignature,
        shaders: &FShaderMap,
    ) -> Result<Self, String> {
        #[allow(unsafe_code)]
        // SAFETY: LENS_FLARE_ROOT serialized bytes share the identical signature across all four stages.
        let root: ID3D12RootSignature =
            unsafe { device.CreateRootSignature(0, &shaders.lens_flare_blur_vertex) }
                .map_err(|e| format!("Create lens flare signature: {e}"))?;
        let additive = |desc: &mut D3D12_GRAPHICS_PIPELINE_STATE_DESC| {
            desc.RTVFormats[0] = DXGI_FORMAT_R16G16B16A16_FLOAT;
            desc.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
            desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: TRUE,
                SrcBlend: D3D12_BLEND_ONE,
                DestBlend: D3D12_BLEND_ONE,
                BlendOp: D3D12_BLEND_OP_ADD,
                SrcBlendAlpha: D3D12_BLEND_ONE,
                DestBlendAlpha: D3D12_BLEND_ONE,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                LogicOp: D3D12_LOGIC_OP_NOOP,
                RenderTargetWriteMask: 15,
                ..Default::default()
            };
        };
        let blur = FD3D12DynamicRHI::graphics_pipeline(
            device,
            &root,
            &shaders.lens_flare_blur_vertex,
            &shaders.lens_flare_blur_pixel,
            additive,
        )
        .map_err(|e| format!("Create lens flare blur PSO: {e}"))?;
        let composite = FD3D12DynamicRHI::graphics_pipeline(
            device,
            &root,
            &shaders.lens_flare_composite_vertex,
            &shaders.lens_flare_composite_pixel,
            additive,
        )
        .map_err(|e| format!("Create lens flare composite PSO: {e}"))?;
        let downsample = uav::compute_pso(device, deferred_root, &shaders.lens_flare_downsample)
            .map_err(|e| format!("Create lens flare downsample PSO: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: Querying RTV handle increment on the live owning device.
        let rtv_stride = unsafe {
            device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize
        };
        Ok(Self {
            root,
            downsample,
            blur,
            composite,
            extent: [0; 2],
            rtv_stride,
            downsampled: None,
            blur_rt: None,
            flare_rt: None,
            rtv: None,
            blur_srv: None,
            comp_srv: None,
            bokeh_key: None,
        })
    }

    /// Allocate one RGBA16F render target initialized to black clear value and compute SRV state.
    fn alloc_rt(device: &ID3D12Device, [w, h]: [u32; 2]) -> Result<ID3D12Resource, String> {
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(w),
            Height: h,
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
        let clear = D3D12_CLEAR_VALUE {
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            Anonymous: D3D12_CLEAR_VALUE_0 { Color: [0.; 4] },
        };
        let mut resource = None;
        #[allow(unsafe_code)]
        // SAFETY: Resource and clear value descriptors remain live across synchronous creation.
        unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                Some(&clear),
                &mut resource,
            )
        }
        .map_err(|e| format!("Allocate lens flare target: {e}"))?;
        resource.ok_or_else(|| "Null lens flare target".into())
    }

    /// Ensure 1/8-res buffer, Blur/Flare render targets, and descriptor heaps match current extent.
    fn allocate_targets(&mut self, device: &ID3D12Device, extent: [u32; 2]) -> Result<(), String> {
        if self.extent == extent && self.flare_rt.is_some() {
            return Ok(());
        }
        let bytes = extent[0] as usize * extent[1] as usize * 8;
        let downsampled = FD3D12DynamicRHI::commit_buffer(
            device,
            bytes.max(8),
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        )
        .map_err(|e| format!("Lens flare downsample buffer: {e}"))?;
        let blur_rt = Self::alloc_rt(device, extent)?;
        let flare_rt = Self::alloc_rt(device, extent)?;
        let rtv_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            NumDescriptors: 2,
            ..Default::default()
        };
        let srv_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 2,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: Newly allocated heaps remain owned on FLensFlarePass beyond GPU execution.
        let (rtv, blur_srv, comp_srv, stride) = unsafe {
            let rtv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&rtv_desc)
                .map_err(|e| format!("Flare RTV: {e}"))?;
            let blur_srv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&srv_desc)
                .map_err(|e| format!("Flare Blur SRV: {e}"))?;
            let comp_srv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&srv_desc)
                .map_err(|e| format!("Flare Comp SRV: {e}"))?;
            let mut dst = rtv.GetCPUDescriptorHandleForHeapStart();
            device.CreateRenderTargetView(&blur_rt, None, dst);
            dst.ptr += self.rtv_stride;
            device.CreateRenderTargetView(&flare_rt, None, dst);
            (
                rtv,
                blur_srv,
                comp_srv,
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
                    as usize,
            )
        };
        Self::write_target_srvs(
            device,
            &downsampled,
            &blur_rt,
            &blur_srv,
            &comp_srv,
            extent,
            stride,
        );
        self.extent = extent;
        self.downsampled = Some(downsampled);
        self.blur_rt = Some(blur_rt);
        self.flare_rt = Some(flare_rt);
        self.rtv = Some(rtv);
        self.blur_srv = Some(blur_srv);
        self.comp_srv = Some(comp_srv);
        self.bokeh_key = None;
        Ok(())
    }

    /// Populate structured buffer and blur texture SRVs for both lens flare graphics heaps.
    fn write_target_srvs(
        device: &ID3D12Device,
        downsampled: &ID3D12Resource,
        blur_rt: &ID3D12Resource,
        blur_srv: &ID3D12DescriptorHeap,
        comp_srv: &ID3D12DescriptorHeap,
        extent: [u32; 2],
        stride: usize,
    ) {
        let buf_srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_UNKNOWN,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV {
                    NumElements: extent[0] * extent[1],
                    StructureByteStride: 8,
                    ..Default::default()
                },
            },
        };
        let rt_srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: Shader-visible heaps hold two reserved slots matching LENS_FLARE_ROOT.
        unsafe {
            let b0 = blur_srv.GetCPUDescriptorHandleForHeapStart();
            device.CreateShaderResourceView(downsampled, Some(&buf_srv), b0);
            let c0 = comp_srv.GetCPUDescriptorHandleForHeapStart();
            device.CreateShaderResourceView(downsampled, Some(&buf_srv), c0);
            let c1 = D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: c0.ptr + stride,
            };
            device.CreateShaderResourceView(blur_rt, Some(&rt_srv), c1);
        }
    }

    /// Resize targets if needed and bind the active or white fallback bokeh texture into slot t1.
    fn configure(
        &mut self,
        device: &ID3D12Device,
        params: Option<rhi::FRHILensFlareParameters>,
        primary_extent: [u32; 2],
        bokeh: Option<(u64, &ID3D12Resource, bool)>,
        fallback: Option<&ID3D12Resource>,
    ) -> Result<(), String> {
        let Some(lf) = params.filter(|p| p.intensity > 0.0 && p.bokeh_size > 0.001) else {
            return Ok(());
        };
        let [hw, hh] = primary_extent.map(|n| n.div_ceil(2).max(1));
        let flare_extent = [hw.div_ceil(4).max(1), hh.div_ceil(4).max(1)];
        self.allocate_targets(device, flare_extent)?;
        let key = bokeh
            .filter(|_| lf.bokeh_shape.is_some())
            .map_or((0, false), |(d, _, srgb)| (d, srgb));
        if self.bokeh_key != Some(key) {
            let resource = bokeh
                .filter(|_| lf.bokeh_shape.is_some())
                .map(|(_, r, _)| r)
                .or(fallback)
                .ok_or("Missing lens flare bokeh texture")?;
            let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: if key.1 {
                    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
                } else {
                    DXGI_FORMAT_R8G8B8A8_UNORM
                },
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV {
                        MipLevels: 1,
                        ..Default::default()
                    },
                },
            };
            #[allow(unsafe_code)]
            // SAFETY: Slot 1 of blur_srv is allocated for the retained bokeh texture resource.
            unsafe {
                let stride = device
                    .GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
                    as usize;
                let heap = self.blur_srv.as_ref().ok_or("Missing blur SRV heap")?;
                let slot1 = D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: heap.GetCPUDescriptorHandleForHeapStart().ptr + stride,
                };
                device.CreateShaderResourceView(resource, Some(&srv), slot1);
            }
            self.bokeh_key = Some(key);
        }
        Ok(())
    }

    /// Execute LensFlareDownsampleCS, instanced Bokeh splat Blur, and 8-layer additive Composite.
    fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        half_res: &ID3D12Resource,
        lf: &rhi::FRHILensFlareParameters,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let [fw, fh] = self.extent;
        let downsampled = self
            .downsampled
            .as_ref()
            .ok_or("Missing lens flare buffer")?;
        let blur_rt = self.blur_rt.as_ref().ok_or("Missing lens flare blur RT")?;
        let flare_rt = self.flare_rt.as_ref().ok_or("Missing lens flare RT")?;
        let rtv = self.rtv.as_ref().ok_or("Missing lens flare RTV")?;
        let blur_srv = self.blur_srv.as_ref().ok_or("Missing blur SRV")?;
        let comp_srv = self.comp_srv.as_ref().ok_or("Missing composite SRV")?;
        dump.begin(
            "PostProcessing/LensFlareDownsample",
            &["PostProcessing.SceneColor.HalfRes"],
        );
        #[allow(unsafe_code)]
        // SAFETY: Compute root signature is DEFERRED_ROOT with valid half-res SRV and scratch UAV.
        unsafe {
            list.SetPipelineState(&self.downsample);
            list.SetComputeRootShaderResourceView(8, half_res.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, downsampled.GetGPUVirtualAddress());
            list.Dispatch(fw.div_ceil(8), fh.div_ceil(8), 1);
        }
        dump.end();
        let res = FLensFlareResources {
            downsampled,
            blur_rt,
            flare_rt,
            rtv,
            blur_srv,
            comp_srv,
        };
        let mut consts = self.blur_constants(lf, [fw, fh]);
        self.record_blur(list, &res, &consts, dump);
        self.record_composite(list, &res, lf, &mut consts, dump);
        Ok(())
    }

    /// Pack twelve 32-bit LensFlareConstants starting with bokeh kernel and guard band scaling.
    fn blur_constants(&self, lf: &rhi::FRHILensFlareParameters, [fw, fh]: [u32; 2]) -> [u32; 12] {
        let kernel = lf.bokeh_size * fw as f32 * 0.01;
        let area_inv = 1.0 / (kernel * kernel).max(1.0);
        [
            fw,
            fh,
            (1.0 / fw.max(1) as f32).to_bits(),
            (1.0 / fh.max(1) as f32).to_bits(),
            kernel.to_bits(),
            lf.threshold.to_bits(),
            area_inv.to_bits(),
            0.5_f32.to_bits(),
            1.0_f32.to_bits(),
            1.0_f32.to_bits(),
            1.0_f32.to_bits(),
            1.0_f32.to_bits(),
        ]
    }

    /// Rasterize instanced additive bokeh quads from the 1/8-res structured flare buffer.
    fn record_blur(
        &self,
        list: &ID3D12GraphicsCommandList,
        res: &FLensFlareResources<'_>,
        consts: &[u32; 12],
        dump: &mut dump_gpu::FDump,
    ) {
        let [fw, fh] = self.extent;
        let viewport = D3D12_VIEWPORT {
            Width: fw as f32,
            Height: fh as f32,
            MaxDepth: 1.,
            ..Default::default()
        };
        let scissor = RECT {
            left: 0,
            top: 0,
            right: fw as i32,
            bottom: fh as i32,
        };
        FD3D12DynamicRHI::transition(
            list,
            res.downsampled,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        FD3D12DynamicRHI::transition(
            list,
            res.blur_rt,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        dump.begin(
            "PostProcessing/LensFlareBlur",
            &["PostProcessing.SceneColor.HalfRes"],
        );
        #[allow(unsafe_code)]
        // SAFETY: Blur RT, structured SRV, and bokeh SRV stay alive on self through execution.
        unsafe {
            let blur_rtv = res.rtv.GetCPUDescriptorHandleForHeapStart();
            list.ClearRenderTargetView(blur_rtv, &[0.; 4], None);
            list.OMSetRenderTargets(1, Some(&blur_rtv), false, None);
            list.RSSetViewports(&[viewport]);
            list.RSSetScissorRects(&[scissor]);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&self.blur);
            list.SetDescriptorHeaps(&[Some(res.blur_srv.clone())]);
            list.SetGraphicsRootDescriptorTable(
                1,
                res.blur_srv.GetGPUDescriptorHandleForHeapStart(),
            );
            list.SetGraphicsRoot32BitConstants(0, 12, consts.as_ptr().cast(), 0);
            list.DrawInstanced(6, fw * fh, 0, 0);
            list.OMSetRenderTargets(0, None, false, None);
        }
        dump.end();
        FD3D12DynamicRHI::transition(
            list,
            res.downsampled,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        FD3D12DynamicRHI::transition(
            list,
            res.blur_rt,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
    }

    /// Composite up to eight centered mirrored additive burst layers from the blurred bokeh target.
    fn record_composite(
        &self,
        list: &ID3D12GraphicsCommandList,
        res: &FLensFlareResources<'_>,
        lf: &rhi::FRHILensFlareParameters,
        consts: &mut [u32; 12],
        dump: &mut dump_gpu::FDump,
    ) {
        FD3D12DynamicRHI::transition(
            list,
            res.flare_rt,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        dump.begin("PostProcessing/LensFlareComposite", &[]);
        #[allow(unsafe_code)]
        // SAFETY: Flare RT and composite SRV heap remain live across all eight burst draws.
        unsafe {
            let flare_rtv = D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: res.rtv.GetCPUDescriptorHandleForHeapStart().ptr + self.rtv_stride,
            };
            list.ClearRenderTargetView(flare_rtv, &[0.; 4], None);
            list.OMSetRenderTargets(1, Some(&flare_rtv), false, None);
            list.SetPipelineState(&self.composite);
            list.SetDescriptorHeaps(&[Some(res.comp_srv.clone())]);
            list.SetGraphicsRootDescriptorTable(
                1,
                res.comp_srv.GetGPUDescriptorHandleForHeapStart(),
            );
            let hdr = [
                lf.tint[0] * lf.intensity * 0.25,
                lf.tint[1] * lf.intensity * 0.25,
                lf.tint[2] * lf.intensity * 0.25,
            ];
            for tint in lf.tints {
                let scale = (tint[3] * 7.0 - 3.5) * 2.0;
                if scale.abs() < 1e-6 || (tint[0] == 0. && tint[1] == 0. && tint[2] == 0.) {
                    continue;
                }
                consts[8] = (hdr[0] * tint[0]).to_bits();
                consts[9] = (hdr[1] * tint[1]).to_bits();
                consts[10] = (hdr[2] * tint[2]).to_bits();
                consts[11] = scale.to_bits();
                list.SetGraphicsRoot32BitConstants(0, 12, consts.as_ptr().cast(), 0);
                list.DrawInstanced(6, 1, 0, 0);
            }
            list.OMSetRenderTargets(0, None, false, None);
        }
        dump.end();
        FD3D12DynamicRHI::transition(
            list,
            res.blur_rt,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        FD3D12DynamicRHI::transition(
            list,
            res.flare_rt,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
    }
}

/// Borrowed lens flare target and heap descriptors for a single post-processing pass.
struct FLensFlareResources<'a> {
    downsampled: &'a ID3D12Resource,
    blur_rt: &'a ID3D12Resource,
    flare_rt: &'a ID3D12Resource,
    rtv: &'a ID3D12DescriptorHeap,
    blur_srv: &'a ID3D12DescriptorHeap,
    comp_srv: &'a ID3D12DescriptorHeap,
}

/// Transient per-frame scene inputs consumed by the post-processing pipeline.
pub(super) struct FPostProcessFrame<'a> {
    pub(super) textures: &'a render_target::FSceneTextures,
    pub(super) base_pass: Option<&'a base_pass::FBasePass>,
    pub(super) scene_address: u64,
    pub(super) dimensions: &'a [u32; 8],
    pub(super) frame_index: u32,
    pub(super) output: &'a ID3D12Resource,
}

pub(super) struct FEyeAdaptationPass {
    deferred_root: ID3D12RootSignature,
    fxaa: Option<FFXAAPass>,
    authoring_overlay: ID3D12PipelineState,
    compose: [ID3D12PipelineState; 2],
    curve: Option<FExposureCompensationCurve>,
    correction: Option<ID3D12Resource>,
    pub(super) bloom: bloom::FBloomPass,
    lens_flares: FLensFlarePass,
    ambient_cubemap: ID3D12PipelineState,
    motion_blur: ID3D12PipelineState,
    pp_composite_root: ID3D12RootSignature,
    pp_composite: ID3D12PipelineState,
    view_time: f32,
    downsample: ID3D12PipelineState,
    clear: ID3D12PipelineState,
    histogram: ID3D12PipelineState,
    convert: ID3D12PipelineState,
    adapt: ID3D12PipelineState,
    combine_luts: ID3D12PipelineState,
    tonemap: ID3D12PipelineState,
    settings: Option<FRHIEyeAdaptationParameters>,
    buffers: Option<FExposureBuffers>,
    extent: [u32; 2],
    last: Option<f32>,
    pending: Option<f32>,
}

impl FEyeAdaptationPass {
    /// Construct the metering, temporal adaptation and display pipelines with the deferred root.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        shaders: &FShaderMap,
    ) -> Result<Self, String> {
        let pipeline = |code: &[u8]| uav::compute_pso(device, root, code);
        #[allow(unsafe_code)]
        // SAFETY: ComposePostProcessMaterialCS embeds PP_COMP_ROOT bytes valid for root creation.
        let pp_composite_root: ID3D12RootSignature =
            unsafe { device.CreateRootSignature(0, &shaders.post_process_material_composite) }
                .map_err(|e| format!("PostProcess composite root signature: {e}"))?;
        let pp_composite = uav::compute_pso(
            device,
            &pp_composite_root,
            &shaders.post_process_material_composite,
        )
        .map_err(|e| format!("PostProcess composite PSO: {e}"))?;
        Ok(Self {
            deferred_root: root.clone(),
            bloom: bloom::FBloomPass::new(device, root, shaders)
                .map_err(|e| format!("Create bloom: {e}"))?,
            lens_flares: FLensFlarePass::new(device, root, shaders)?,
            ambient_cubemap: pipeline(&shaders.ambient_cubemap_composite)
                .map_err(|e| format!("Ambient cubemap PSO: {e}"))?,
            motion_blur: pipeline(&shaders.motion_blur_apply)
                .map_err(|e| format!("Motion blur PSO: {e}"))?,
            pp_composite_root,
            pp_composite,
            view_time: 0.,
            downsample: pipeline(&shaders.scene_half_res)
                .map_err(|e| format!("Scene color downsample PSO: {e}"))?,
            clear: pipeline(&shaders.histogram_clear)
                .map_err(|e| format!("Histogram clear PSO: {e}"))?,
            histogram: pipeline(&shaders.histogram).map_err(|e| format!("Histogram PSO: {e}"))?,
            convert: pipeline(&shaders.histogram_convert)
                .map_err(|e| format!("Histogram conversion PSO: {e}"))?,
            adapt: pipeline(&shaders.eye_adaptation).map_err(|e| format!("Adaptation PSO: {e}"))?,
            combine_luts: pipeline(&shaders.combine_luts)
                .map_err(|e| format!("Combine LUTs PSO: {e}"))?,
            tonemap: pipeline(&shaders.tonemap).map_err(|e| format!("Tonemap PSO: {e}"))?,
            fxaa: shaders
                .fxaa
                .as_ref()
                .map(|map| FFXAAPass::new(device, map))
                .transpose()
                .map_err(|e| format!("Create FXAA: {e}"))?,
            authoring_overlay: pipeline(&shaders.authoring_overlay)
                .map_err(|e| format!("Create overlay PSO: {e}"))?,
            compose: [
                pipeline(&shaders.compose_display[0])
                    .map_err(|e| format!("Create editor display pipeline: {e}"))?,
                pipeline(&shaders.compose_display[1])
                    .map_err(|e| format!("Create filtered display pipeline: {e}"))?,
            ],
            settings: None,
            curve: None,
            correction: None,
            buffers: None,
            extent: [0; 2],
            last: None,
            pending: None,
        })
    }

    /// Keep metering history independent of viewport size and transient scene storage.
    pub(super) fn configure(
        rhi: &mut FD3D12DynamicRHI,
        parameters: Option<FRHIEyeAdaptationParameters>,
        extent: [u32; 2],
        view_time: f32,
    ) -> Result<(), String> {
        if !view_time.is_finite() {
            return Err("Invalid exposure view clock".into());
        }
        rhi.eye.view_time = view_time;
        if rhi.eye.last.is_some_and(|last| last > view_time) {
            rhi.eye.last = None;
        }
        if parameters.is_none() {
            rhi.eye.last = None;
        }
        rhi.eye.pending = None;
        rhi.eye.extent = extent;
        FExposureCompensationCurve::update(rhi, parameters.and_then(|p| p.compensation_curve))
            .map_err(|e| format!("Resolve exposure LUT: {e}"))?;
        Self::update_correction(rhi, parameters.as_ref().map(|p| &p.color_correction))
            .map_err(|e| format!("Bind color correction: {e}"))?;
        rhi.eye.settings = parameters;
        let Some(p) = parameters else { return Ok(()) };
        if [p.percentiles, p.luminance, p.log_range, p.speed, p.slopes]
            .into_iter()
            .flatten()
            .chain(p.scene_color_tint)
            .chain(p.chromatic_aberration)
            .chain(p.bloom_dirt_mask_tint)
            .any(|v| !v.is_finite())
            || p.luminance_weights
                .iter()
                .any(|v| !v.is_finite() || *v < 0.)
            || !(0.0..=1.).contains(&p.black_influence)
            || !p.start_distance.is_finite()
            || p.start_distance < 0.
            || p.log_range[1] <= p.log_range[0]
            || p.luminance[1] < p.luminance[0]
            || p.percentiles[1] < p.percentiles[0]
        {
            return Err(format!("Invalid exposure settings {p:?}"));
        }
        bloom::FBloomPass::configure(rhi, p.bloom, extent)
            .map_err(|e| format!("Configure bloom: {e}"))?;
        if p.lens_flares.is_some_and(|lf| lf.bokeh_shape.is_none()) {
            rhi.prepare_white_bokeh()?;
        }
        let bokeh_entry = rhi
            .eye
            .active_texture(
                rhi.lens_flare_bokeh.as_ref(),
                super::texture::EPostProcessTextureSlot::LensFlareBokeh,
            )
            .map(|(d, tex, srgb)| (d, &tex.resource, srgb));
        rhi.eye.lens_flares.configure(
            &rhi.device,
            p.lens_flares,
            extent,
            bokeh_entry,
            rhi.bokeh_fallback.as_ref().map(|f| &f.resource),
        )?;
        let needed = storage(extent).map_err(|e| format!("Exposure extent: {e}"))?;
        if let Some(buffers) = rhi.eye.buffers.as_ref() {
            let mut capacity = buffers.capacity;
            for (size, request) in capacity.iter_mut().zip(needed) {
                *size = (*size).max(request);
            }
            if capacity != buffers.capacity {
                let (scene, half_res, motion_blur) =
                    FExposureBuffers::allocate_scene(rhi, capacity)
                        .map_err(|e| format!("Grow metering targets: {e}"))?;
                let current = rhi
                    .eye
                    .buffers
                    .as_mut()
                    .ok_or("Missing persistent exposure storage")?;
                current.scene = scene;
                current.half_res = half_res;
                current.motion_blur = motion_blur;
                current.capacity = capacity;
            }
        } else {
            rhi.eye.buffers = Some(
                FExposureBuffers::new(rhi, needed).map_err(|e| format!("Exposure storage: {e}"))?,
            );
        }
        Ok(())
    }

    /// Expose the composited lens flare HDR texture when lens flares are enabled.
    pub(super) fn lens_flare_resource(&self) -> Option<&ID3D12Resource> {
        let active = self
            .settings
            .as_ref()
            .and_then(|s| s.lens_flares)
            .is_some_and(|lf| lf.intensity > 0.0 && lf.bokeh_size > 0.001);
        active
            .then_some(self.lens_flares.flare_rt.as_ref())
            .flatten()
    }

    /// Match a cached post-process texture against the current view settings digest.
    pub(super) fn active_texture<'a>(
        &self,
        cached: Option<&'a (u64, FD3D12Texture, bool)>,
        slot: super::texture::EPostProcessTextureSlot,
    ) -> Option<(u64, &'a FD3D12Texture, bool)> {
        let wanted = self.settings.as_ref().and_then(|s| match slot {
            super::texture::EPostProcessTextureSlot::GradingLut => s.color_grading_lut,
            super::texture::EPostProcessTextureSlot::BloomDirtMask => s.bloom_dirt_mask,
            super::texture::EPostProcessTextureSlot::LensFlareBokeh => {
                s.lens_flares.and_then(|lf| lf.bokeh_shape)
            }
        })?;
        cached
            .filter(|(digest, _, _)| *digest == wanted)
            .map(|(digest, tex, srgb)| (*digest, tex, *srgb))
    }

    /// Expose the immutable LUT exposure pair to the sky capture and observer passes.
    pub(super) fn sky_history(&self) -> Option<(&ID3D12Resource, u64)> {
        self.settings.as_ref()?;
        self.last?;
        let history = &self.buffers.as_ref()?.history[0];
        Some((
            history,
            (FExposureBuffers::HISTORY_BYTES / FExposureBuffers::SKY_STATE_BYTES) as u64,
        ))
    }

    /// Make the last completed metering result readable by lighting and histogram conversion.
    pub(super) fn prepare_history(
        &self,
        list: &ID3D12GraphicsCommandList,
        dump: &mut dump_gpu::FDump,
    ) -> Result<Option<u64>, String> {
        if self.settings.is_none() {
            return Ok(None);
        }
        if let Some(upload) = self.correction.as_ref() {
            dump.upload_range(
                "ColorCorrectionParameters",
                upload,
                "StructuredFloat4",
                0,
                std::mem::size_of::<rhi::FRHIColorCorrectionParameters>() as u32,
            )
            .map_err(|e| format!("Record grading operators: {e}"))?;
        }
        let previous = &self
            .buffers
            .as_ref()
            .ok_or("Missing previous metering buffers")?
            .history[0];
        if self.last.is_some() {
            dump.upload(
                "PreviousEyeAdaptationBuffer",
                previous,
                "StructuredFloat4",
                [2, 1],
                false,
            )
            .map_err(|e| format!("Capture prior view exposure: {e}"))?;
        }
        FD3D12DynamicRHI::transition(
            list,
            previous,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        #[allow(unsafe_code)]
        // SAFETY: The read-only history allocation survives until the last consumer has retired.
        unsafe {
            Ok(self.last.map(|_| previous.GetGPUVirtualAddress()))
        }
    }

    /// Reuse the frame input and reflection parameters after their last scene trace.
    fn bind_curve(
        &self,
        list: &ID3D12GraphicsCommandList,
        previous: &ID3D12Resource,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let mut constants = [0u32, 0, 1_f32.to_bits(), 0];
        let names = [
            "Histogram",
            "PreviousEyeAdaptationBuffer",
            "ExposureCompensationCurveLUT",
        ];
        let (resource, inputs) = if let Some(curve) = &self.curve {
            let p = curve.parameters;
            constants = [
                p.scale_bias[0].to_bits(),
                p.scale_bias[1].to_bits(),
                p.luminance_max.to_bits(),
                p.samples.len() as u32,
            ];
            dump.exposure_curve(&curve.upload, constants[3])
                .map_err(|e| format!("Record exposure compensation input: {e}"))?;
            (&curve.upload, &names[..])
        } else {
            (previous, &names[..2])
        };
        #[allow(unsafe_code)]
        // SAFETY: The root SRV and four constants are live for the adaptation dispatch only.
        unsafe {
            list.SetComputeRootShaderResourceView(1, resource.GetGPUVirtualAddress());
            list.SetComputeRoot32BitConstants(9, 4, constants.as_ptr().cast(), 0);
        }
        dump.begin("PostProcessing/EyeAdaptation", inputs);
        Ok(())
    }

    /// Expose the live HDR allocation while its producer still owns it.
    pub(super) fn linear_target(&self) -> Option<&ID3D12Resource> {
        self.settings.as_ref()?;
        self.buffers.as_ref().map(|b| &b.scene)
    }

    /// Select the radiance target and bind the metering controls for the current camera.
    pub(super) fn begin(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        display: u64,
    ) -> Result<u64, String> {
        if self.settings.is_some() {
            self.pending = Some(self.view_time);
        }
        self.bind_parameters(list);
        let target = if self.settings.is_some() {
            let buffers = self.buffers.as_ref().ok_or("No exposure color")?;
            FD3D12DynamicRHI::transition(
                list,
                &buffers.scene,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
            #[allow(unsafe_code)]
            // SAFETY: The frame retains the scene UAV through the graphics fence.
            unsafe {
                buffers.scene.GetGPUVirtualAddress()
            }
        } else {
            display
        };
        Ok(target)
    }

    /// Restore the metering constants after world tracing borrows the deferred root range.
    pub(super) fn bind_parameters(&self, list: &ID3D12GraphicsCommandList) {
        use render_core::FShaderParameterStruct;
        let parameters = self
            .settings
            .map_or_else(FEyeAdaptationParameters::default, |p| {
                FEyeAdaptationParameters {
                    percentiles: p.percentiles,
                    luminance: p.luminance,
                    log_range: p.log_range,
                    speed: p.speed,
                    delta_seconds: self.last.map_or(0., |last| self.view_time - last),
                    has_history: u32::from(self.last.is_some()),
                    apply_exposure: 1,
                    force_target: 0,
                }
            });
        let bytes = parameters.parameter_bytes();
        #[allow(unsafe_code)]
        // SAFETY: The deferred root reserves twelve DWORDs at b6.
        unsafe {
            list.SetComputeRoot32BitConstants(14, 12, bytes.as_ptr().cast(), 0)
        }
    }

    /// Generate the two bases of the eight-frame quantization pattern.
    fn grain_random(frame: u32, base: u32) -> f32 {
        let mut index = frame & 7;
        let mut sum = 0.;
        let mut factor = 1.;
        while index != 0 {
            factor /= base as f32;
            sum += (index % base) as f32 * factor;
            index /= base;
        }
        sum
    }

    /// Retain immutable correction rows until a post-process volume changes the view.
    fn update_correction(
        rhi: &mut FD3D12DynamicRHI,
        params: Option<&rhi::FRHIColorCorrectionParameters>,
    ) -> Result<(), String> {
        use render_core::FShaderParameterStruct;
        let Some(params) = params else {
            rhi.eye.correction = None;
            return Ok(());
        };
        if rhi.eye.correction.is_some()
            && rhi
                .eye
                .settings
                .as_ref()
                .is_some_and(|s| s.color_correction == *params)
        {
            return Ok(());
        }
        if !params
            .operators
            .iter()
            .flatten()
            .chain(&params.thresholds)
            .chain(&params.white_balance)
            .chain(&params.grading_lut)
            .all(|x| x.is_finite())
        {
            return Err("Non-finite grading transform".into());
        }
        let data = params.parameter_bytes();
        let upload = rhi
            .buffer(data.len(), D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate color correction: {e}"))?;
        FD3D12DynamicRHI::upload_regions(&upload, &[(0, data)])
            .map_err(|e| format!("Upload color correction: {e}"))?;
        rhi.eye.correction = Some(upload);
        Ok(())
    }

    /// Bind film controls and the current frame's output quantization before volume generation.
    fn combine(
        &self,
        list: &ID3D12GraphicsCommandList,
        correction: &ID3D12Resource,
        grading: &rhi::FRHIColorGradingParameters,
        frame: u32,
    ) {
        use render_core::FShaderParameterStruct;
        let size = rhi::FRHIColorGradingParameters::LUT_SIZE;
        let row = [
            Self::grain_random(frame, 2),
            Self::grain_random(frame, 3),
            1. / 1023.,
            size as f32,
        ];
        let groups = size.div_ceil(4);
        #[allow(unsafe_code)]
        // SAFETY: The packed grading block and grain vector exactly fill the sixteen b5 root constants.
        unsafe {
            list.SetPipelineState(&self.combine_luts);
            list.SetComputeRootShaderResourceView(8, correction.GetGPUVirtualAddress());
            list.SetComputeRoot32BitConstants(12, 12, grading.parameter_bytes().as_ptr().cast(), 0);
            list.SetComputeRoot32BitConstants(12, 4, row.as_ptr().cast(), 12);
            list.Dispatch(groups, groups, groups);
        }
    }

    /// Report whether the primary buffer uses packed viewport rows for the Slate pass.
    pub(super) fn packed_display(&self) -> bool {
        self.settings.is_some() && self.fxaa.is_some()
    }

    /// Composite up to four active ambient cubemaps additively onto SceneColor before fog.
    pub(super) fn composite_ambient_cubemaps(
        &self,
        list: &ID3D12GraphicsCommandList,
        textures: &render_target::FSceneTextures,
        cubes: &[rhi::FRHIPostProcessCube<'_>],
        scene_address: u64,
        dimensions: &[u32; 8],
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        if cubes.is_empty() {
            return Ok(());
        }
        let Some(buffers) = &self.buffers else {
            return Ok(());
        };
        let [w, h] = self.extent;
        #[allow(unsafe_code)]
        // SAFETY: Deferred root, scene buffer, and cubemap SRVs t58..t61 remain valid across submission.
        unsafe {
            list.SetComputeRootSignature(&self.deferred_root);
            list.SetComputeRootShaderResourceView(0, scene_address);
            list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
            textures.sample_deferred(list);
            list.SetComputeRootUnorderedAccessView(5, buffers.scene.GetGPUVirtualAddress());
            list.SetPipelineState(&self.ambient_cubemap);
            for (slot, cube) in cubes.iter().take(4).enumerate() {
                let mips = (cube.mips.len() / 6).max(1) as f32;
                let abs_diffuse = (mips - 3.0).max(0.0);
                let prev_eye_right = [
                    cube.color[0],
                    cube.color[1],
                    cube.color[2],
                    0.0,
                    0.0,
                    0.0,
                    abs_diffuse,
                    mips,
                ];
                dump.begin(
                    "AmbientCubemap",
                    &["GBufferA", "GBufferB", "GBufferC", "SceneDepth"],
                );
                list.SetComputeRoot32BitConstants(12, 8, prev_eye_right.as_ptr().cast(), 0);
                list.SetComputeRoot32BitConstant(9, slot as u32, 3);
                list.Dispatch(w.div_ceil(8), h.div_ceil(8), 1);
                dump.end();
                FD3D12DynamicRHI::uav_barrier(list);
            }
        }
        self.bind_parameters(list);
        Ok(())
    }

    /// Restore DEFERRED_ROOT bindings and descriptor heaps after running a graphics or custom root pass.
    fn restore_deferred_compute(
        &self,
        list: &ID3D12GraphicsCommandList,
        textures: &render_target::FSceneTextures,
        scene_address: u64,
        dimensions: &[u32; 8],
    ) {
        #[allow(unsafe_code)]
        // SAFETY: DEFERRED_ROOT resources and scene texture descriptor heap remain live on the frame.
        unsafe {
            list.SetComputeRootSignature(&self.deferred_root);
            list.SetComputeRootShaderResourceView(0, scene_address);
            list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
            textures.sample_deferred(list);
        }
        self.bind_parameters(list);
    }

    /// Dispatch motion blur onto the scratch UAV and copy updated HDR pixels back into SceneColor.
    fn dispatch_motion_blur(
        &self,
        list: &ID3D12GraphicsCommandList,
        buffers: &FExposureBuffers,
        mb: &rhi::FRHIMotionBlurParameters,
        [w, h]: [u32; 2],
        dump: &mut dump_gpu::FDump,
    ) {
        let ctrl = [
            mb.amount.to_bits(),
            mb.max.to_bits(),
            1.0_f32.to_bits(),
            mb.time_scale.to_bits(),
        ];
        let copy_bytes = u64::from(w) * u64::from(h) * 8;
        dump.begin("PostProcessing/MotionBlur", &["SceneColor", "SceneDepth"]);
        #[allow(unsafe_code)]
        // SAFETY: Both scene (SRV) and motion_blur (UAV) satisfy RDG state transitions and sizing.
        unsafe {
            list.SetPipelineState(&self.motion_blur);
            list.SetComputeRootShaderResourceView(8, buffers.scene.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, buffers.motion_blur.GetGPUVirtualAddress());
            list.SetComputeRoot32BitConstants(9, 4, ctrl.as_ptr().cast(), 0);
            list.SetComputeRoot32BitConstants(
                12,
                16,
                mb.clip_to_prev_clip.as_flattened().as_ptr().cast(),
                0,
            );
            list.Dispatch(w.div_ceil(8), h.div_ceil(8), 1);
            FD3D12DynamicRHI::transition(
                list,
                &buffers.motion_blur,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            );
            FD3D12DynamicRHI::transition(
                list,
                &buffers.scene,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            list.CopyBufferRegion(&buffers.scene, 0, &buffers.motion_blur, 0, copy_bytes);
            FD3D12DynamicRHI::transition(
                list,
                &buffers.scene,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
            FD3D12DynamicRHI::transition(
                list,
                &buffers.motion_blur,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
        }
        dump.end();
    }

    /// Dispatch metering and adaptation entirely on the graphics queue before the final display pass.
    pub(super) fn finish(
        &self,
        list: &ID3D12GraphicsCommandList,
        allocator: &mut FRDGAllocator,
        frame: &FPostProcessFrame<'_>,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let FPostProcessFrame {
            textures,
            base_pass,
            scene_address,
            dimensions,
            frame_index,
            output,
        } = *frame;
        let Some(settings) = self.settings else {
            return Ok(());
        };
        let buffers = self
            .buffers
            .as_ref()
            .ok_or("Missing adaptation resources")?;
        let [w, h] = self.extent;
        let filter = settings.fxaa.zip(self.fxaa.as_ref());
        let filtered = filter.is_some();
        let [previous, next] = &buffers.history;
        let force_target = settings.force_target || self.last.is_none();
        dump.metering(
            FRHIEyeAdaptationParameters {
                force_target,
                ..settings
            },
            self.last.map_or(0., |last| self.view_time - last),
        );
        dump.buffer("SceneColor", &buffers.scene, "PF_FloatRGBA", [w, h])
            .map_err(|e| format!("Dump HDR scene: {e}"))?;
        let [hw, hh] = self.extent.map(|n| n.div_ceil(2));
        let plan = FExposurePlan {
            capacity: buffers.capacity,
            display_extent: textures.display_extent,
            filtered,
            family_extent: textures.family_extent,
            upscale: self.packed_display(),
            motion_blur: settings.motion_blur.is_some_and(|mb| {
                mb.valid_history && mb.amount > 0.001 && mb.max > 0.001 && mb.time_scale > 0.0
            }),
            post_materials: base_pass.is_some_and(base_pass::FBasePass::has_post_process_materials),
            lens_flares: settings
                .lens_flares
                .is_some_and(|lf| lf.intensity > 0.0 && lf.bokeh_size > 0.001)
                && self.lens_flares.flare_rt.is_some(),
        };
        let mut bloom = None;
        RenderThreadToken::scope(|owner| {
            FRDGBuilder::execute(
                allocator,
                owner,
                |graph| FExposureCommand::setup(graph, &plan),
                |context, command| {
                    dump.graph_pass("PostProcessing", &context);
                    command
                        .transition(&context, list, buffers, textures)
                        .map_err(|e| format!("Apply exposure barriers: {e}"))?;
                    #[allow(unsafe_code)]
                    // SAFETY: The root descriptors reference disjoint, transitioned allocations sized for these dispatches.
                    unsafe {
                        match command.stage {
                            EExposurePass::MotionBlur => {
                                if let Some(mb) = settings.motion_blur.as_ref() {
                                    self.dispatch_motion_blur(list, buffers, mb, [w, h], dump);
                                }
                            }
                            EExposurePass::PostProcessMaterials => {
                                if let Some(bp) = base_pass {
                                    bp.record_post_process_materials(
                                        list,
                                        &buffers.scene,
                                        &self.pp_composite_root,
                                        &self.pp_composite,
                                        dump,
                                    )
                                    .map_err(|e| format!("Execute PP materials: {e}"))?;
                                    self.restore_deferred_compute(list, textures, scene_address, dimensions);
                                }
                            }
                            EExposurePass::Downsample => {
                                list.SetPipelineState(&self.downsample);
                                list.SetComputeRootShaderResourceView(
                                    8,
                                    buffers.scene.GetGPUVirtualAddress(),
                                );
                                list.SetComputeRootShaderResourceView(
                                    6,
                                    previous.GetGPUVirtualAddress(),
                                );
                                list.SetComputeRootUnorderedAccessView(
                                    5,
                                    buffers.half_res.GetGPUVirtualAddress(),
                                );
                                dump.begin(
                                    "PostProcessing/Downsample/Bilinear",
                                    &["SceneColor", "PreviousEyeAdaptationBuffer"],
                                );
                                list.Dispatch(hw.div_ceil(8), hh.div_ceil(8), 1);
                                dump.end();
                                dump.buffer(
                                    "PostProcessing.SceneColor.HalfRes",
                                    &buffers.half_res,
                                    "PF_FloatRGB",
                                    [hw, hh],
                                )
                                .map_err(|e| format!("Capture downsampled scene: {e}"))?;
                            }
                            EExposurePass::Clear => {
                                list.SetPipelineState(&self.clear);
                                list.SetComputeRootUnorderedAccessView(
                                    5,
                                    buffers.histogram.GetGPUVirtualAddress(),
                                );
                                dump.begin("PostProcessing/HistogramClear", &[]);
                                list.Dispatch(1, 1, 1);
                                dump.end();
                            }
                            EExposurePass::Scatter => {
                                // Reuse the vertex coordinates and deferred flags after the last geometry pass.
                                let [red, green, blue] = settings.luminance_weights;
                                let controls = [
                                    red,
                                    green,
                                    blue,
                                    settings.black_influence,
                                    settings.slopes[0],
                                    settings.slopes[1],
                                ];
                                list.SetComputeRoot32BitConstants(
                                    2,
                                    6,
                                    controls.as_ptr().cast(),
                                    0,
                                );
                                list.SetComputeRoot32BitConstant(
                                    14,
                                    settings.start_distance.to_bits(),
                                    10,
                                );
                                list.SetComputeRoot32BitConstant(14, u32::from(force_target), 11);
                                list.SetPipelineState(&self.histogram);
                                list.SetComputeRootShaderResourceView(
                                    8,
                                    buffers.half_res.GetGPUVirtualAddress(),
                                );
                                dump.begin(
                                    "PostProcessing/HistogramAtomic",
                                    &[
                                        "PostProcessing.SceneColor.HalfRes",
                                        "PreviousEyeAdaptationBuffer",
                                    ],
                                );
                                list.Dispatch(hh, 1, 1);
                                dump.end();
                                dump.buffer(
                                    "Histogram.Scatter32",
                                    &buffers.histogram,
                                    "PF_R32_UINT",
                                    [128, 1],
                                )
                                .map_err(|e| format!("Dump histogram counters: {e}"))?;
                            }
                            EExposurePass::Convert => {
                                list.SetPipelineState(&self.convert);
                                list.SetComputeRootShaderResourceView(
                                    8,
                                    buffers.histogram.GetGPUVirtualAddress(),
                                );
                                list.SetComputeRootShaderResourceView(
                                    6,
                                    previous.GetGPUVirtualAddress(),
                                );
                                list.SetComputeRootUnorderedAccessView(
                                    5,
                                    buffers.converted.GetGPUVirtualAddress(),
                                );
                                dump.begin(
                                    "PostProcessing/HistogramConvert",
                                    &["Histogram.Scatter32", "PreviousEyeAdaptationBuffer"],
                                );
                                list.Dispatch(1, 1, 1);
                                dump.end();
                                dump.buffer(
                                    "Histogram",
                                    &buffers.converted,
                                    "PF_A32B32G32R32F",
                                    [16, 2],
                                )
                                .map_err(|e| format!("Dump converted histogram: {e}"))?;
                            }
                            EExposurePass::Adapt => {
                                list.SetPipelineState(&self.adapt);
                                list.SetComputeRootShaderResourceView(
                                    8,
                                    buffers.converted.GetGPUVirtualAddress(),
                                );
                                list.SetComputeRootUnorderedAccessView(
                                    5,
                                    next.GetGPUVirtualAddress(),
                                );
                                self.bind_curve(list, previous, dump)
                                    .map_err(|e| format!("Bind exposure LUT: {e}"))?;
                                list.Dispatch(1, 1, 1);
                                dump.end();
                                dump.buffer("EyeAdaptationBuffer", next, "EyeHistory", [2, 1])
                                    .map_err(|e| format!("Dump exposure: {e}"))?;
                                list.SetComputeRoot32BitConstant(14, 1, 10);
                                list.SetComputeRoot32BitConstant(14, 0, 11);
                            }
                            EExposurePass::LensFlares => {
                                if let Some(lf) = settings.lens_flares.as_ref() {
                                    self.lens_flares
                                        .record(list, &buffers.half_res, lf, dump)
                                        .map_err(|e| format!("Render lens flares: {e}"))?;
                                    self.restore_deferred_compute(list, textures, scene_address, dimensions);
                                    list.SetComputeRoot32BitConstant(14, 1, 10);
                                    list.SetComputeRoot32BitConstant(14, 0, 11);
                                }
                            }
                            EExposurePass::Bloom => {
                                list.SetComputeRootShaderResourceView(
                                    6,
                                    next.GetGPUVirtualAddress(),
                                );
                                bloom = self
                                    .bloom
                                    .apply(list, dump, &buffers.half_res, settings.bloom)
                                    .map_err(|e| format!("Apply Gaussian bloom: {e}"))?;
                            }
                            EExposurePass::CombineLuts => {
                                let correction = self
                                    .correction
                                    .as_ref()
                                    .ok_or("Missing color correction parameters")?;
                                dump.begin(
                                    "PostProcessing/CombineLUTs",
                                    &["ColorCorrectionParameters"],
                                );
                                self.combine(
                                    list,
                                    correction,
                                    &settings.color_grading,
                                    frame_index,
                                );
                                dump.texture(
                                    "CombineLUTs",
                                    &textures.color_grading,
                                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                                )
                                .map_err(|e| format!("Capture grading volume: {e}"))?;
                                dump.end();
                            }
                            EExposurePass::Tonemap => {
                                let tonemap_controls = [
                                    settings.scene_color_tint[0],
                                    settings.scene_color_tint[1],
                                    settings.scene_color_tint[2],
                                    settings.chromatic_aberration[2],
                                    settings.chromatic_aberration[0],
                                    settings.chromatic_aberration[1],
                                    0.,
                                    0.,
                                ];
                                let has_flares = plan.lens_flares;
                                let dirt_controls = [
                                    settings.bloom_dirt_mask_tint[0].to_bits(),
                                    settings.bloom_dirt_mask_tint[1].to_bits(),
                                    settings.bloom_dirt_mask_tint[2].to_bits(),
                                    u32::from(settings.bloom_dirt_mask.is_some())
                                        | (u32::from(has_flares) << 1),
                                ];
                                list.SetPipelineState(&self.tonemap);
                                list.SetComputeRootShaderResourceView(
                                    8,
                                    buffers.scene.GetGPUVirtualAddress(),
                                );
                                list.SetComputeRootShaderResourceView(
                                    6,
                                    next.GetGPUVirtualAddress(),
                                );
                                list.SetComputeRoot32BitConstants(
                                    12,
                                    8,
                                    tonemap_controls.as_ptr().cast(),
                                    0,
                                );
                                list.SetComputeRoot32BitConstants(
                                    9,
                                    4,
                                    dirt_controls.as_ptr().cast(),
                                    0,
                                );
let inputs=[
                                    "SceneColor",
                                    "EyeAdaptationBuffer",
                                    "Translucency",
                                    "TranslucencyModulate",
                                    "CombineLUTs",
                                    bloom.unwrap_or_default(),
                                ];
                                dump.begin(
&format!("PostProcessing/Tonemap {w}x{h}"),
                                &inputs[..5 + usize::from(bloom.is_some())],
                                );
                                list.Dispatch(w.div_ceil(8), h.div_ceil(8), 1);
                                dump.texture(
                                    "Tonemap",
                                    &textures.tonemap,
                                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                                )
                                .map_err(|e| format!("Capture tone output: {e}"))?;
                                dump.end();
                            }
                            EExposurePass::Fxaa => {
                                let (quality, pass) =
                                    filter.ok_or("FXAA scheduled without a pixel shader")?;
                                dump.begin(
                                    &format!("PostProcessing/FXAA(Quality={})", quality as u8),
                                    &["Tonemap"],
                                );
                                pass.draw(list, textures, quality, self.extent)
                                    .map_err(|e| format!("Draw FXAA: {e}"))?;
                                dump.texture(
                                    "FXAA",
                                    &textures.fxaa,
                                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                                )
                                .map_err(|e| format!("Capture FXAA: {e}"))?;
                                dump.end();
                            }
EExposurePass::AuthoringOverlay=>{
 dump.begin("PostProcessing/ComposePrimitivesToOverlay",&["EditorPrimitiveColor","EditorPrimitivesDepth","SceneDepth"]);
 list.SetPipelineState(&self.authoring_overlay);
 list.Dispatch(w.div_ceil(8),h.div_ceil(8),1);
 dump.texture("Composite.AuthoringOverlay",&textures.overlay,D3D12_RESOURCE_STATE_UNORDERED_ACCESS).map_err(|e|format!("Capture editor overlay: {e}"))?;
 dump.end();
}
EExposurePass::EditorDisplay=>{
let source=if filtered{"FXAA"}else{"Tonemap"};
dump.begin("PostProcessing/CompositeAuthoringOverlay",&[source,"Composite.AuthoringOverlay"]);
list.SetPipelineState(&self.compose[usize::from(filtered)]);
list.SetComputeRootUnorderedAccessView(5,output.GetGPUVirtualAddress());
list.Dispatch(w.div_ceil(8),h.div_ceil(8),1);
dump.texture("Composite.Primitives",&textures.composite,D3D12_RESOURCE_STATE_UNORDERED_ACCESS).map_err(|e|format!("Read authoring overlay: {e}"))?;
dump.end();
}
EExposurePass::Upscale=>{
let pass=self.fxaa.as_ref().ok_or("No spatial filter pipeline")?;
let [width,height]=textures.family_extent;
dump.begin(&format!("PostProcessing/Upscale(PrimaryToOutput Method={}) {w}x{h} -> {width}x{height}",settings.upscale_method as u32),&["Composite.Primitives"]);
pass.upscale(list,textures,self.extent,&settings).map_err(|e|format!("Scale primary view: {e}"))?;
dump.end();
}
EExposurePass::Publish=>{
let [width,height]=textures.family_extent;
let pitch=render_target::FSceneTextures::output_pitch(width);
FD3D12DynamicRHI::transition(list,output,D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_COPY_DEST);
FD3D12DynamicRHI::copy_format(list,&textures.view_family,output,[width,height,1],pitch,DXGI_FORMAT_R10G10B10A2_UNORM);
FD3D12DynamicRHI::transition(list,output,D3D12_RESOURCE_STATE_COPY_DEST,D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
}
                        }
                    }
                    Ok(())
                },
            )
        })
        .map_err(|e| format!("Run exposure passes: {e}"))?;
        textures.release_display(list, filtered, self.packed_display());
        Ok(())
    }

    /// Publish the latest exposure only after a successful frame, leaving idle Slate frames untouched.
    pub(super) fn complete(&mut self) {
        if let Some(now) = self.pending.take()
            && let Some(buffers) = &mut self.buffers
        {
            buffers.history.swap(0, 1);
            self.last = Some(now);
        }
    }
}
