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
    Tonemap,
}

struct FExposureCommand {
    stage: EExposurePass,
    resources: [FRDGResourceHandle; 6],
}

impl FExposureCommand {
    /// Describe the direct-queue exposure chain and its persistent history imports.
    fn setup(graph: &mut FRDGBuilder<'_, Self>, [full, half]: [usize; 2]) -> Result<(), String> {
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
        let command = |stage| Self { stage, resources };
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
        let tonemap = graph.add_pass("Tonemap", F::COMPUTE | F::NEVER_CULL, |p| {
            p.buffer_srv(scene)?;
            p.buffer_srv(next)?;
            Ok(command(EExposurePass::Tonemap))
        })?;
        graph
            .add_pass_dependency(bloom, tonemap)
            .map_err(|e| format!("Bind bloom output: {e}"))
    }

    /// Translate access only for the raw compute resources owned by this chain.
    fn state(access: A) -> Result<D3D12_RESOURCE_STATES, String> {
        match access {
            A::UNKNOWN => Ok(D3D12_RESOURCE_STATE_COMMON),
            A::SRV_COMPUTE => Ok(D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
            A::UAV_COMPUTE => Ok(D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
            _ => Err(format!("Unsupported exposure access {access:?}")),
        }
    }

    /// Resolve graph transitions against the persistent physical buffer pool.
    fn transition(
        &self,
        context: &FRDGPassContext<'_>,
        list: &ID3D12GraphicsCommandList,
        buffers: &FExposureBuffers,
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
            let index = self
                .resources
                .iter()
                .position(|id| *id == barrier.resource)
                .ok_or_else(|| format!("Unbound buffer in {}", context.name))?;
            let before =
                Self::state(barrier.before.access).map_err(|e| format!("Producer state: {e}"))?;
            let after =
                Self::state(barrier.after.access).map_err(|e| format!("Consumer state: {e}"))?;
            if before == after && after == D3D12_RESOURCE_STATE_UNORDERED_ACCESS {
                #[allow(unsafe_code)]
                // SAFETY: A null UAV barrier orders all outstanding unordered writes on this list.
                unsafe {
                    list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                        Anonymous: D3D12_RESOURCE_BARRIER_0 {
                            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
                        },
                    }]);
                }
            } else {
                FD3D12DynamicRHI::transition(list, physical[index], before, after);
            }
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

pub(super) struct FEyeAdaptationPass {
    curve: Option<FExposureCompensationCurve>,
    pub(super) bloom: bloom::FBloomPass,
    view_time: f32,
    downsample: ID3D12PipelineState,
    clear: ID3D12PipelineState,
    histogram: ID3D12PipelineState,
    convert: ID3D12PipelineState,
    adapt: ID3D12PipelineState,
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
            tonemap: pipeline(&shaders.tonemap).map_err(|e| format!("Tonemap PSO: {e}"))?,
            settings: None,
            curve: None,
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
        rhi.eye.settings = parameters;
        let Some(p) = parameters else { return Ok(()) };
        if [p.percentiles, p.luminance, p.log_range, p.speed, p.slopes]
            .into_iter()
            .flatten()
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

    /// Dispatch metering and adaptation entirely on the graphics queue before the final display pass.
    pub(super) fn finish(
        &self,
        list: &ID3D12GraphicsCommandList,
        allocator: &mut FRDGAllocator,
        display: u64,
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
                |graph| FExposureCommand::setup(graph, buffers.capacity),
                |context, command| {
                    dump.graph_pass("PostProcessing", &context);
                    command
                        .transition(&context, list, buffers)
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
                            EExposurePass::Tonemap => {
                                list.SetPipelineState(&self.tonemap);
                                list.SetComputeRootShaderResourceView(
                                    8,
                                    buffers.scene.GetGPUVirtualAddress(),
                                );
                                list.SetComputeRootShaderResourceView(
                                    6,
                                    next.GetGPUVirtualAddress(),
                                );
                                list.SetComputeRootUnorderedAccessView(5, display);
                                let inputs = [
                                    "SceneColor",
                                    "EyeAdaptationBuffer",
                                    "Translucency",
                                    "EditorPrimitiveColor",
                                    "EditorPrimitivesDepth",
                                    bloom.unwrap_or_default(),
                                ];
                                dump.begin(
                                    "PostProcessing/Tonemap",
                                    &inputs[..5 + usize::from(bloom.is_some())],
                                );
                                list.Dispatch(w.div_ceil(8), h.div_ceil(8), 1);
                                dump.end();
                            }
                        }
                    }
                    Ok(())
                },
            )
        })
        .map_err(|e| format!("Run exposure passes: {e}"))?;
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
