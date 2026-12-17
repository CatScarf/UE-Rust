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
    Downsample,
    Clear,
    Scatter,
    Convert,
    Adapt,
    Bloom,
    CombineLuts,
    Tonemap,
    Fxaa,
    AuthoringOverlay,
    EditorDisplay,
    Upscale,
    Publish,
}

struct FExposureCommand {
    stage: EExposurePass,
    resources: [FRDGResourceHandle; 6],
    lut: FRDGResourceHandle,
    tonemap: FRDGResourceHandle,
    fxaa: FRDGResourceHandle,
    overlay: FRDGResourceHandle,
    composite: FRDGResourceHandle,
    family: FRDGResourceHandle,
}

impl FExposureCommand {
    /// Describe the direct-queue exposure chain and its persistent history imports.
    fn setup(
        graph: &mut FRDGBuilder<'_, Self>,
        [full, half]: [usize; 2],
        [width, height]: [u32; 2],
        filtered: bool,
        family_extent: [u32; 2],
        upscale: bool,
    ) -> Result<(), String> {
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
        let resources = [scene, previous, half_res, histogram, converted, next].map(|v| v.handle());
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
    /// Size both scene surfaces separately from the persistent histogram and exposure pair.
    fn allocate_scene(
        rhi: &FD3D12DynamicRHI,
        capacity: [usize; 2],
    ) -> Result<(ID3D12Resource, ID3D12Resource), String> {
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
        let (scene, half_res) = Self::allocate_scene(rhi, capacity)
            .map_err(|e| format!("Allocate metering targets: {e}"))?;
        Ok(Self {
            scene,
            half_res,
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

pub(super) struct FEyeAdaptationPass {
    fxaa: Option<FFXAAPass>,
    authoring_overlay: ID3D12PipelineState,
    compose: [ID3D12PipelineState; 2],
    curve: Option<FExposureCompensationCurve>,
    correction: Option<ID3D12Resource>,
    pub(super) bloom: bloom::FBloomPass,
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
        Ok(Self {
            bloom: bloom::FBloomPass::new(device, root, shaders)
                .map_err(|e| format!("Create bloom: {e}"))?,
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
        let needed = storage(extent).map_err(|e| format!("Exposure extent: {e}"))?;
        if let Some(buffers) = rhi.eye.buffers.as_ref() {
            let mut capacity = buffers.capacity;
            for (size, request) in capacity.iter_mut().zip(needed) {
                *size = (*size).max(request);
            }
            if capacity != buffers.capacity {
                let (scene, half_res) = FExposureBuffers::allocate_scene(rhi, capacity)
                    .map_err(|e| format!("Grow metering targets: {e}"))?;
                let current = rhi
                    .eye
                    .buffers
                    .as_mut()
                    .ok_or("Missing persistent exposure storage")?;
                current.scene = scene;
                current.half_res = half_res;
                current.capacity = capacity;
            }
        } else {
            rhi.eye.buffers = Some(
                FExposureBuffers::new(rhi, needed).map_err(|e| format!("Exposure storage: {e}"))?,
            );
        }
        Ok(())
    }

    /// Match a cached post-process texture against the current view settings digest.
    pub(super) fn active_texture<'a>(
        &self,
        cached: Option<&'a (u64, FD3D12Texture, bool)>,
        lut: bool,
    ) -> Option<(u64, &'a FD3D12Texture, bool)> {
        let wanted = self.settings.as_ref().and_then(|s| {
            if lut {
                s.color_grading_lut
            } else {
                s.bloom_dirt_mask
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

    /// Dispatch metering and adaptation entirely on the graphics queue before the final display pass.
    pub(super) fn finish(
        &self,
        list: &ID3D12GraphicsCommandList,
        allocator: &mut FRDGAllocator,
        textures: &render_target::FSceneTextures,
        frame_index: u32,
        output: &ID3D12Resource,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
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
        let mut bloom = None;
        RenderThreadToken::scope(|owner| {
            FRDGBuilder::execute(
                allocator,
                owner,
                |graph| {
                    FExposureCommand::setup(
                        graph,
                        buffers.capacity,
                        textures.display_extent,
                        filtered,
textures.family_extent,
self.packed_display(),
                    )
                },
                |context, command| {
                    dump.graph_pass("PostProcessing", &context);
                    command
                        .transition(&context, list, buffers, textures)
                        .map_err(|e| format!("Apply exposure barriers: {e}"))?;
                    #[allow(unsafe_code)]
                    // SAFETY: The root descriptors reference disjoint, transitioned allocations sized for these dispatches.
                    unsafe {
                        match command.stage {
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
                                let dirt_controls = [
                                    settings.bloom_dirt_mask_tint[0].to_bits(),
                                    settings.bloom_dirt_mask_tint[1].to_bits(),
                                    settings.bloom_dirt_mask_tint[2].to_bits(),
                                    u32::from(settings.bloom_dirt_mask.is_some()),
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
