use super::*;
use render_core::dump_gpu::{FCapture, FPass, FResource};
use std::path::PathBuf;

const QUERIES: u32 = 4096;

use render_core::dump_gpu::FTemporalHistorySample;

pub(super) struct FDump(Option<FFrame>, Option<FHistoryReadback>);

/// Keep validation readbacks separate from pass recording, timestamps and disk output.
struct FHistoryReadback {
    device: ID3D12Device,
    list: ID3D12GraphicsCommandList,
    copies: Vec<FReadback>,
}

enum FCopySource {
    Texture(DXGI_FORMAT),
    SkyCube { mip: u32, levels: u32 },
    Buffer(u64),
}

struct FStagingTexture {
    size: [u32; 2],
    format: DXGI_FORMAT,
    resource: ID3D12Resource,
}

struct FFrame {
    staging: Vec<FStagingTexture>,
    staging_views: Vec<ID3D12DescriptorHeap>,
    device: ID3D12Device,
    list: ID3D12GraphicsCommandList,
    heap: ID3D12QueryHeap,
    times: ID3D12Resource,
    frequency: u64,
    used: u32,
    passes: Vec<FPass>,
    copies: Vec<FReadback>,
    metering: Option<(rhi::FRHIEyeAdaptationParameters, f32)>,
    output: FCapture,
    card_tables: Option<[[usize; 2]; 5]>,
    lighting: [[usize; 2]; 10],
    direct_lights: [usize; 2],
}

struct FReadback {
    resource: ID3D12Resource,
    pitch: usize,
    row: usize,
    height: usize,
    info: FResource,
}

impl FDump {
    /// Only read history planes during the presentation preflight.
    pub(super) fn checking_histories(&self) -> bool {
        self.1.is_some()
    }

    /// Route a producer to the selected frame or to the non-exporting stability window.
    fn capture_plane(
        &mut self,
        src: &ID3D12Resource,
        state: D3D12_RESOURCE_STATES,
        info: FResource,
        row: usize,
        pitch: usize,
        source: FCopySource,
    ) -> Result<(), String> {
        if let Some(frame) = &mut self.0 {
            frame
                .copy(src, state, info, row, pitch, source)
                .map_err(|e| format!("Record GPU resource: {e}"))?;
        } else if let Some(check) = &mut self.1 {
            let copy = FReadback::record(
                &check.device,
                &check.list,
                src,
                state,
                info,
                (row, pitch),
                source,
            )
            .map_err(|e| format!("Stage temporal producer: {e}"))?;
            check.copies.push(copy);
        }
        Ok(())
    }

    /// Reuse the selected frame's existing readbacks when it closes the stability window.
    pub(super) fn histories(&self) -> Result<FTemporalHistorySample, String> {
        let copies = if let Some(frame) = &self.0 {
            &frame.copies
        } else {
            &self.1.as_ref().ok_or("Missing validation copies")?.copies
        };
        let mut result = FTemporalHistorySample::default();
        for plane in copies {
            let info = &plane.info;
            if !FTemporalHistorySample::requires(&info.name) {
                continue;
            }
            let data = read_rows(&plane.resource, plane.pitch, plane.row, plane.height)
                .map_err(|e| format!("Read {} after frame fence: {e}", info.name))?;
            result
                .record(&info.name, &info.format, info.extent, &data)
                .map_err(|e| format!("Observe {}: {e}", info.name))?;
        }
        Ok(result)
    }
    /// Serialize graph metadata only when a capture owns this frame.
    pub(super) fn graph_pass(
        &mut self,
        scope: &str,
        context: &render_core::render_graph_pass::FRDGPassContext<'_>,
    ) {
        if let Some(frame) = &mut self.0 {
            frame.output.record_graph_pass(scope, context);
        }
    }

    /// Allocate independent timestamps only for the frame selected by the editor.
    pub(super) fn new(
        rhi: &FD3D12DynamicRHI,
        list: &ID3D12GraphicsCommandList,
        path: Option<PathBuf>,
    ) -> Result<Self, String> {
        let Some(path) = path else {
            let history = rhi.sample_histories.then(|| FHistoryReadback {
                device: rhi.device.clone(),
                list: list.clone(),
                copies: Vec::new(),
            });
            return Ok(Self(None, history));
        };
        let output = FCapture::open(&path).map_err(|e| format!("Open GPU dump: {e}"))?;
        let mut heap = None;
        let desc = D3D12_QUERY_HEAP_DESC {
            Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
            Count: QUERIES,
            NodeMask: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The heap descriptor is valid and both COM objects remain live for recording.
        let frequency = unsafe {
            rhi.device
                .CreateQueryHeap(&desc, &mut heap)
                .map_err(|e| format!("Dump query heap: {e}"))?;
            rhi.queue
                .GetTimestampFrequency()
                .map_err(|e| format!("Dump timestamp frequency: {e}"))?
        };
        if frequency == 0 {
            return Err("Invalid GPU timestamp frequency".into());
        }
        let times = rhi
            .buffer(QUERIES as usize * 8, D3D12_HEAP_TYPE_READBACK)
            .map_err(|e| format!("Dump timestamps: {e}"))?;
        Ok(Self(
            Some(FFrame {
                staging: Vec::new(),
                staging_views: Vec::new(),
                device: rhi.device.clone(),
                list: list.clone(),
                heap: heap.ok_or("Missing dump timestamp heap")?,
                times,
                frequency,
                metering: None,
                card_tables: None,
                lighting: Default::default(),
                direct_lights: [0; 2],

                used: 0,
                passes: Vec::new(),
                copies: Vec::new(),
                output,
            }),
            None,
        ))
    }

    /// Keep the exact histogram constants with the selected GPU frame.
    pub(super) fn metering(&mut self, settings: rhi::FRHIEyeAdaptationParameters, delta: f32) {
        if let Some(frame) = &mut self.0 {
            frame.metering = Some((settings, delta));
        }
    }

    /// Retain scene ranges for the single captured frame without extra GPU copies.
    pub(super) fn card_tables(
        &mut self,
        tables: [[usize; 2]; 5],
        lighting: [[usize; 2]; 10],
        direct_lights: [usize; 2],
    ) {
        if let Some(frame) = &mut self.0 {
            frame.card_tables = Some(tables);
            frame.lighting = lighting;
            frame.direct_lights = direct_lights;
        }
    }

    /// Associate precomputed inputs with the scene upload without attributing CPU work to the GPU.
    pub(super) fn begin_upload(&mut self, images: &[rhi::FRHIExternalImage]) {
        if self.active() {
            let inputs: Vec<_> = images.iter().map(|image| image.name).collect();
            self.begin("Frame/Upload", &inputs);
        }
    }

    /// Record only the table views that were captured for this frame.
    pub(super) fn begin_probe_trace(&mut self, event: &str, inputs: &[&str]) {
        if self.0.as_ref().is_some_and(|f| f.card_tables.is_some()) {
            let mut bindings = inputs.to_vec();
            bindings.extend([
                "Lumen.Cards",
                "FRayTracingScene::InstanceBuffer",
                "InlineRayTracingBindingData",
                "Lumen.MeshCards",
                "Lumen.PageTable",
                "Lumen.SceneInstanceIndexToMeshCardsIndexBuffer",
                "Lumen.SurfaceCache.Depth",
                "Lumen.SurfaceCache.Emissive",
                "Lumen.SceneFinalLighting",
            ]);
            self.begin(event, &bindings);
        } else {
            self.begin(event, inputs);
        }
    }

    /// Tell shaders when the diagnostic channels are consumed.
    pub(super) fn active(&self) -> bool {
        self.0.is_some()
    }

    /// Begin a timestamp pair after all preceding readbacks.
    pub(super) fn begin(&mut self, name: &str, inputs: &[&str]) {
        if let Some(frame) = &mut self.0 {
            frame.passes.push(FPass::new(name, inputs));
            frame.stamp();
        }
    }

    /// End a pass before issuing capture-only copy commands.
    pub(super) fn end(&mut self) {
        if let Some(frame) = &mut self.0 {
            frame.stamp();
        }
    }

    /// Expand sampled BC values on the GPU with the mounted texture dump shader.
    pub(super) fn compressed_texture(
        &mut self,
        name: &str,
        source: &ID3D12Resource,
        copy: &texture_copy::FTextureCopy,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        #[allow(unsafe_code)]
        // SAFETY: The physical atlas owns this live single-sample texture throughout the frame.
        let desc = unsafe { source.GetDesc() };
        let format = match desc.Format {
            DXGI_FORMAT_BC5_UNORM => DXGI_FORMAT_R16G16_FLOAT,
            DXGI_FORMAT_BC7_UNORM | DXGI_FORMAT_BC6H_UF16 => DXGI_FORMAT_R16G16B16A16_FLOAT,
            other => return Err(format!("Unsupported compressed dump {name}: {other:?}")),
        };
        let width = u32::try_from(desc.Width).map_err(|e| format!("Read width of {name}: {e}"))?;
        let size = [width, desc.Height];
        let texture = if let Some(existing) = frame
            .staging
            .iter()
            .find(|item| item.size == size && item.format == format)
        {
            existing.resource.clone()
        } else {
            let resource = FD3D12DynamicRHI::surface_texture(&frame.device, size, format, true)
                .map_err(|e| format!("Allocate staging texture for {name}: {e}"))?;
            frame.staging.push(FStagingTexture {
                size,
                format,
                resource: resource.clone(),
            });
            resource
        };
        let heap = copy
            .stage_texture(&frame.device, &frame.list, source, &texture, size)
            .map_err(|e| format!("Dispatch texture decoding for {name}: {e}"))?;
        frame.staging_views.push(heap);
        self.texture(name, &texture, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)
            .map_err(|e| format!("Read staged texture {name}: {e}"))
    }

    /// Copy a single non-MSAA target using the actual D3D12 storage format.
    pub(super) fn texture(
        &mut self,
        name: &str,
        source: &ID3D12Resource,
        state: D3D12_RESOURCE_STATES,
    ) -> Result<(), String> {
        if !(self.active() || self.checking_histories() && FTemporalHistorySample::requires(name)) {
            return Ok(());
        }
        #[allow(unsafe_code)]
        // SAFETY: The texture is retained by the current viewport.
        let d = unsafe { source.GetDesc() };
        if d.SampleDesc.Count != 1
            || !matches!(
                d.Dimension,
                D3D12_RESOURCE_DIMENSION_TEXTURE2D | D3D12_RESOURCE_DIMENSION_TEXTURE3D
            )
        {
            return Err(format!("Unsupported dump target {name}"));
        }
        let (format, bpp) = match d.Format {
            DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_D32_FLOAT | DXGI_FORMAT_R32_FLOAT => {
                ("PF_R32_FLOAT", 4)
            }
            DXGI_FORMAT_R11G11B10_FLOAT => ("PF_FloatR11G11B10", 4),
            DXGI_FORMAT_R8_UNORM => ("PF_G8", 1),
            DXGI_FORMAT_R16_UNORM => ("PF_G16", 2),
            DXGI_FORMAT_R16_FLOAT => ("PF_R16F", 2),
            DXGI_FORMAT_R16_UINT => ("PF_R16_UINT", 2),
            DXGI_FORMAT_R8G8_UNORM => ("PF_R8G8", 2),
            DXGI_FORMAT_R16G16_UNORM => ("PF_G16R16", 4),
            DXGI_FORMAT_R16G16_FLOAT => ("PF_G16R16F", 4),
            DXGI_FORMAT_R32G32B32A32_UINT => ("PF_R32G32B32A32_UINT", 16),
            DXGI_FORMAT_R10G10B10A2_UNORM => ("PF_A2B10G10R10", 4),
            DXGI_FORMAT_R32G32B32A32_FLOAT => ("PF_A32B32G32R32F", 16),
            DXGI_FORMAT_R16G16B16A16_FLOAT => ("PF_FloatRGBA", 8),
            DXGI_FORMAT_R8G8B8A8_TYPELESS
            | DXGI_FORMAT_R8G8B8A8_UNORM
            | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => ("PF_R8G8B8A8", 4),
            DXGI_FORMAT_B8G8R8A8_UNORM
            | DXGI_FORMAT_B8G8R8A8_TYPELESS
            | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => ("PF_B8G8R8A8", 4),
            other => return Err(format!("Unsupported {name} capture format {other:?}")),
        };
        let extent = [d.Width as u32, d.Height];
        let row = extent[0] as usize * bpp;
        let mut info = FResource::new(name, format, extent);
        if d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D {
            info.depth = u32::from(d.DepthOrArraySize);
        }
        self.capture_plane(
            source,
            state,
            info,
            row,
            row.next_multiple_of(256),
            FCopySource::Texture(d.Format),
        )
        .map_err(|e| format!("Capture texture {name}: {e}"))
    }

    /// Export the half-precision compensation samples as a single-row image.
    pub(super) fn exposure_curve(
        &mut self,
        source: &ID3D12Resource,
        count: u32,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        let bytes = count as usize * 2;
        frame
            .copy(
                source,
                D3D12_RESOURCE_STATE_GENERIC_READ,
                FResource::new("ExposureCompensationCurveLUT", "PF_R16F", [count, 1]),
                bytes,
                bytes,
                FCopySource::Buffer(0),
            )
            .map_err(|e| format!("Capture exposure curve: {e}"))
    }

    /// Copy an exact range from an immutable upload heap without changing its generic-read state.
    pub(super) fn upload_range(
        &mut self,
        name: &str,
        source: &ID3D12Resource,
        format: &str,
        offset: u64,
        bytes: u32,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        #[allow(unsafe_code)]
        // SAFETY: The frame owns this upload until every range copy has completed.
        let desc = unsafe { source.GetDesc() };
        let end = offset
            .checked_add(u64::from(bytes))
            .ok_or_else(|| format!("Readback range overflow in {name}"))?;
        if bytes == 0 || desc.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER || end > desc.Width {
            return Err(format!(
                "Invalid {name} upload range {offset}..{end} for {} bytes",
                desc.Width
            ));
        }
        frame
            .copy(
                source,
                D3D12_RESOURCE_STATE_GENERIC_READ,
                FResource::new(name, format, [0, 0]),
                bytes as usize,
                bytes as usize,
                FCopySource::Buffer(offset),
            )
            .map_err(|e| format!("Read immutable history input {name}: {e}"))
    }

    /// Read only the active segment headers and primitive records from the GPU-resident table.
    pub(super) fn shader_records(
        &mut self,
        source: &ID3D12Resource,
        count: u32,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        let bytes = (count as usize)
            .checked_mul(8)
            .ok_or("Ray record size overflow")?;
        frame
            .copy(
                source,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                FResource::new("InlineRayTracingBindingData", "StructuredUint2", [0, 0]),
                bytes,
                bytes,
                FCopySource::Buffer(0),
            )
            .map_err(|e| format!("Read {count} inline shader records: {e}"))
    }

    /// Copy staged inputs in their post-upload state, including unchanged resident pages.
    pub(super) fn upload(
        &mut self,
        name: &str,
        source: &ID3D12Resource,
        format: &str,
        extent: [u32; 2],
        written: bool,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        #[allow(unsafe_code)]
        // SAFETY: The upload allocation is retained until the queue reaches its frame fence.
        let bytes = unsafe { source.GetDesc() }.Width as usize;
        let bytes = if name == "PreviousEyeAdaptationBuffer" {
            bytes.min(32)
        } else {
            bytes
        };
        let state = if written {
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE
                | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE
        } else {
            D3D12_RESOURCE_STATE_COMMON
        };
        frame
            .copy(
                source,
                state,
                FResource::new(name, format, extent),
                bytes,
                bytes,
                FCopySource::Buffer(0),
            )
            .map_err(|e| format!("Capture input {name}: {e}"))
    }

    /// Capture the active volume without leaking unused rows from a larger allocation.
    pub(super) fn volume(
        &mut self,
        name: &str,
        source: &ID3D12Resource,
        grid: [u32; 3],
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        #[allow(unsafe_code)]
        // SAFETY: The owning fog pass retains this live D3D12 resource through the queue fence.
        let capacity = unsafe { source.GetDesc() }.Width;
        let size = grid
            .into_iter()
            .try_fold(8usize, |n, v| n.checked_mul(v as usize))
            .filter(|&n| n > 0 && n as u64 <= capacity)
            .ok_or("Invalid fog readback size")?;
        let mut resource = FResource::new(name, "PF_FloatRGBA", [grid[0], grid[1]]);
        resource.depth = grid[2];
        frame
            .copy(
                source,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                resource,
                size,
                size,
                FCopySource::Buffer(0),
            )
            .map_err(|e| format!("Read volume {name}: {e}"))
    }

    /// Capture only the active range of a probe buffer before its next alias.
    pub(super) fn probes(
        &mut self,
        name: &str,
        source: &ID3D12Resource,
        format: &str,
        grid: FScreenProbeAtlas,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        let side = grid.resolution.direction_width();
        let rays = (side as usize).pow(2);
        let words = match format {
            "ProbeRays" => 16 + 5 * rays,
            "ProbeFilter" => 7 + 2 * rays,
            "ProbeSH" => 14 + rays,
            _ => return Err(format!("Unknown probe layout {format}")),
        };
        let bytes = grid
            .capacity
            .checked_mul(words * 8)
            .ok_or("Probe readback overflow")?;
        #[allow(unsafe_code)]
        // SAFETY: The live atlas is owned by the active viewport until its graphics fence retires.
        let desc = unsafe { source.GetDesc() };
        if desc.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER || desc.Width < bytes as u64 {
            return Err(format!("Probe allocation cannot hold {bytes} bytes"));
        }
        let mut info = FResource::new(name, format, grid.tiles);
        info.probe_width = Some(side);
        frame
            .copy(
                source,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                info,
                bytes,
                bytes,
                FCopySource::Buffer(0),
            )
            .map_err(|e| format!("Read {name} probe buffer: {e}"))
    }

    /// Read only the placement tail of the cache, before any scratch aliases are reused.
    pub(super) fn placement(
        &mut self,
        name: &str,
        source: &ID3D12Resource,
        offset: u64,
        grid: FScreenProbeAtlas,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        let entries = if name == "AdaptiveScreenProbeData" {
            grid.capacity
        } else {
            grid.uniform
        };
        let bytes = entries
            .checked_mul(8)
            .ok_or("Placement readback overflow")?;
        #[allow(unsafe_code)]
        // SAFETY: The source remains live through submission and the frame fence.
        let desc = unsafe { source.GetDesc() };
        if desc.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER
            || offset
                .checked_add(bytes as u64)
                .is_none_or(|end| end > desc.Width)
        {
            return Err(format!(
                "Invalid {name} placement range at {offset} for {bytes} bytes"
            ));
        }
        frame
            .copy(
                source,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                FResource::new(name, "AdaptivePlacement", grid.tiles),
                bytes,
                bytes,
                FCopySource::Buffer(offset),
            )
            .map_err(|e| format!("Read {name} placement: {e}"))
    }

    /// Store one native packed sky mip as a vertical strip of the six hardware cube faces.
    pub(super) fn sky_faces(
        &mut self,
        name: &str,
        source: &ID3D12Resource,
        mip: u32,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        #[allow(unsafe_code)]
        // SAFETY: The scene retains both cube textures through readback completion.
        let desc = unsafe { source.GetDesc() };
        let levels = u32::from(desc.MipLevels);
        if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
            || desc.Format != DXGI_FORMAT_R11G11B10_FLOAT
            || desc.DepthOrArraySize != 6
            || desc.Width != u64::from(desc.Height)
            || desc.SampleDesc.Count != 1
            || mip >= levels
        {
            return Err(format!("Invalid sky capture {name} mip {mip} of {levels}"));
        }
        let side = (desc.Height >> mip).max(1);
        let row = side as usize * 4;
        let alignment = if side == 1 {
            D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT
        } else {
            D3D12_TEXTURE_DATA_PITCH_ALIGNMENT
        };
        let pitch = row.next_multiple_of(alignment as usize);
        frame
            .copy(
                source,
                D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                FResource::new(name, "PF_FloatR11G11B10", [side, side * 6]),
                row,
                pitch,
                FCopySource::SkyCube { mip, levels },
            )
            .map_err(|e| format!("Read sky texture {name} level {mip}: {e}"))
    }

    /// Capture the compacted page identifiers and their packed hit counts after the UAV barrier.
    pub(super) fn compacted_feedback(
        &mut self,
        source: &ID3D12Resource,
        offset: u64,
        bytes: usize,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        frame
            .copy(
                source,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                FResource::new("Lumen.CompactedFeedback", "StructuredUint2", [0, 0]),
                bytes,
                bytes,
                FCopySource::Buffer(offset),
            )
            .map_err(|e| format!("Read compacted page feedback: {e}"))
    }

    /// Preserve the active feedback allocator and page samples without copying the trace queues.
    pub(super) fn feedback(
        &mut self,
        source: &ID3D12Resource,
        offset: u64,
        capacity: u32,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.0 else {
            return Ok(());
        };
        let bytes = capacity as usize * 8;
        for (name, format, start, size) in [
            ("Lumen.FeedbackAllocator", "StructuredUint", offset, 4),
            ("Lumen.Feedback", "StructuredUint2", offset + 8, bytes),
        ] {
            frame
                .copy(
                    source,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    FResource::new(name, format, [0, 0]),
                    size,
                    size,
                    FCopySource::Buffer(start),
                )
                .map_err(|e| format!("Read surface feedback {name}: {e}"))?;
        }
        Ok(())
    }

    /// Capture a structured buffer at its producer boundary before aliasing or reuse.
    pub(super) fn buffer(
        &mut self,
        name: &str,
        source: &ID3D12Resource,
        format: &str,
        extent: [u32; 2],
    ) -> Result<(), String> {
        if !(self.active() || self.checking_histories() && FTemporalHistorySample::requires(name)) {
            return Ok(());
        }
        #[allow(unsafe_code)]
        // SAFETY: The dispatch owns the buffer through completion of this frame.
        let desc = unsafe { source.GetDesc() };
        // Reused allocations can contain an older, larger viewport and compacted trace queues.
        let bytes = match (name, format) {
            ("ReflectionTemporal", _) | (_, "ReflectionTrace") => Some(24usize),
            (_, "GatherHistory") => Some(32),
            (_, "ShortRangeAO") => Some(8),
            (_, "RadianceCache" | "CardDirectLighting" | "CardAttenuation") => Some(8),
            ("Lumen.RadiosityTiles" | "Lumen.RadiosityIndirectArgs", "PF_R32_UINT")
            | (_, "PF_FloatRGB") => Some(4),
            (_, "ReflectionHistory" | "LightingPair" | "ScreenTraceHistory") => Some(16),
            ("ReflectionSpatial" | "SceneColorBeforeFog" | "SceneColor", _) => Some(8),
            _ => None,
        }
        .map_or(Ok(desc.Width as usize), |step| {
            extent
                .into_iter()
                .try_fold(step, |n, v| n.checked_mul(v as usize))
                .filter(|&n| n <= desc.Width as usize)
                .ok_or_else(|| format!("Invalid {name} readback extent {extent:?}"))
        })?;
        let bytes = if format == "HZB" {
            let active = render_core::hzb::FHZBLayout::new(extent)
                .map_err(|e| format!("Read HZB layout: {e}"))?
                .bytes();
            if active > bytes {
                return Err(format!("HZB requires {active} bytes, available {bytes}"));
            }
            active
        } else {
            bytes
        };
        if desc.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER {
            return Err(format!("{name} is not a buffer"));
        }
        self.capture_plane(
            source,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            FResource::new(name, format, extent),
            bytes,
            bytes,
            FCopySource::Buffer(0),
        )
        .map_err(|e| format!("Capture buffer {name}: {e}"))
    }

    /// Resolve all timestamp pairs before the viewport command list closes.
    pub(super) fn resolve(&self) -> Result<(), String> {
        if let Some(f) = &self.0 {
            if f.used == 0 || f.used > QUERIES || f.used as usize != 2 * f.passes.len() {
                return Err("Unbalanced GPU capture scopes".into());
            }
            #[allow(unsafe_code)]
            // SAFETY: Every resolved slot has been written and the destination covers the full heap.
            unsafe {
                f.list.ResolveQueryData(
                    &f.heap,
                    D3D12_QUERY_TYPE_TIMESTAMP,
                    0,
                    f.used,
                    &f.times,
                    0,
                );
            }
        }
        Ok(())
    }

    /// Stream readbacks after the graphics fence and close the manifest last.
    pub(super) fn finish(
        self,
        external: &[rhi::FRHIExternalImage],
        labels: &[(&str, &str)],
    ) -> Result<(), String> {
        let Some(mut f) = self.0 else { return Ok(()) };
        let times = read_rows(&f.times, 8, 8, f.used as usize)
            .map_err(|e| format!("Read timestamps: {e}"))?;
        for (pass, range) in f.passes.iter_mut().zip(times.as_chunks::<16>().0.iter()) {
            let start = u64::from_le_bytes(
                range[..8]
                    .try_into()
                    .map_err(|e| format!("Pass start: {e}"))?,
            );
            let end = u64::from_le_bytes(
                range[8..]
                    .try_into()
                    .map_err(|e| format!("Pass end: {e}"))?,
            );
            pass.gpu_ms = end.saturating_sub(start) as f64 * 1000. / f.frequency as f64;
        }
        if let Some((p, delta)) = f.metering {
            f.output
                .write_metering(&render_core::dump_gpu::FMeteringParameters {
                    log_range: p.log_range,
                    luminance: p.luminance,
                    percentiles: p.percentiles,
                    weights: p.luminance_weights,
                    black_influence: p.black_influence,
                    speed: p.speed,
                    start_distance: p.start_distance,
                    slopes: p.slopes,
                    delta,
                    force_target: p.force_target,
                    compensation_settings: p.compensation_settings,
                    compensation_transform: p
                        .compensation_curve
                        .map(|c| (c.luminance_max, c.scale_bias)),
                })
                .map_err(|e| format!("Dump histogram constants: {e}"))?;
        }
        f.output
            .write_primitives(labels)
            .map_err(|e| format!("Dump primitive metadata: {e}"))?;
        for image in external {
            let pixels = image.extent.map(|n| n as usize);
            if pixels[0].checked_mul(pixels[1]) != Some(image.texels.len()) {
                return Err(format!("Inconsistent imported image {}", image.name));
            }
            let info = FResource::new(image.name, "PF_FloatRGB", image.extent);
            let data: Vec<u8> = image
                .texels
                .iter()
                .flat_map(|&rgb| render_core::FFloat3Packed::new(rgb).0.to_le_bytes())
                .collect();
            f.output
                .write(info, &data)
                .map_err(|e| format!("Save external {}: {e}", image.name))?;
        }
        for copy in f.copies {
            let data = read_rows(&copy.resource, copy.pitch, copy.row, copy.height)
                .map_err(|e| format!("Map {}: {e}", copy.info.name))?;
            if copy.info.name == "Scene"
                && let Some(tables) = f.card_tables
            {
                let index = copy
                    .info
                    .pass
                    .checked_sub(1)
                    .ok_or("No producer for Lumen card tables")?;
                let producer = f
                    .passes
                    .get_mut(index)
                    .ok_or("Missing scene upload for Lumen cards")?;

                f.output
                    .write_card_tables(
                        &data,
                        tables,
                        f.lighting,
                        f.direct_lights,
                        copy.info.pass,
                        producer,
                    )
                    .map_err(|e| format!("Export surface cache scene tables: {e}"))?;
            }
            f.output
                .write(copy.info, &data)
                .map_err(|e| format!("Write GPU resource: {e}"))?;
        }
        f.output
            .finish(&f.passes)
            .map_err(|e| format!("Publish GPU capture: {e}"))
    }
}

impl FFrame {
    /// Append one bounded direct-queue timestamp.
    fn stamp(&mut self) {
        if self.used < QUERIES {
            #[allow(unsafe_code)]
            // SAFETY: The counter addresses an unused slot in the allocated heap.
            unsafe {
                self.list
                    .EndQuery(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, self.used);
            }
        }
        self.used += 1;
    }

    /// Preserve the producer state across the copy so the ordinary render graph stays unchanged.
    fn copy(
        &mut self,
        src: &ID3D12Resource,
        state: D3D12_RESOURCE_STATES,
        mut info: FResource,
        row: usize,
        pitch: usize,
        source: FCopySource,
    ) -> Result<(), String> {
        info.pass = self.passes.len();
        let pass = self.passes.last_mut().ok_or("Missing dump pass")?;
        pass.outputs.push(info.name.clone());
        let readback = FReadback::record(
            &self.device,
            &self.list,
            src,
            state,
            info,
            (row, pitch),
            source,
        )
        .map_err(|e| format!("Stage pass output: {e}"))?;
        self.copies.push(readback);
        Ok(())
    }
}

impl FReadback {
    /// Record one copy and restore its source for subsequent consumers.
    fn record(
        device: &ID3D12Device,
        list: &ID3D12GraphicsCommandList,
        src: &ID3D12Resource,
        state: D3D12_RESOURCE_STATES,
        info: FResource,
        (row, pitch): (usize, usize),
        source: FCopySource,
    ) -> Result<Self, String> {
        let height = if !matches!(source, FCopySource::Buffer(_)) {
            (info.extent[1] as usize)
                .checked_mul(info.depth as usize)
                .ok_or("Readback volume size overflow")?
        } else {
            1
        };
        let size = pitch.checked_mul(height).ok_or("Readback size overflow")?;
        let resource = FD3D12DynamicRHI::commit_buffer(
            device,
            size,
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_FLAG_NONE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        )
        .map_err(|e| format!("Readback storage: {e}"))?;
        let transition = !matches!(source, FCopySource::SkyCube { .. })
            && state.0 & D3D12_RESOURCE_STATE_COPY_SOURCE.0 == 0;
        if transition {
            FD3D12DynamicRHI::transition(list, src, state, D3D12_RESOURCE_STATE_COPY_SOURCE);
        }
        match source {
            FCopySource::SkyCube { mip, levels } => {
                FD3D12DynamicRHI::copy_cube_mip(
                    list,
                    src,
                    &resource,
                    info.extent[0],
                    pitch as u32,
                    mip,
                    levels,
                );
            }
            FCopySource::Texture(format) => {
                FD3D12DynamicRHI::copy_format(
                    list,
                    src,
                    &resource,
                    [info.extent[0], info.extent[1], info.depth],
                    pitch as u32,
                    format,
                );
            }
            FCopySource::Buffer(offset) => {
                #[allow(unsafe_code)]
                // SAFETY: The validated source range fits both the producer and readback allocations.
                unsafe {
                    list.CopyBufferRegion(&resource, 0, src, offset, size as u64);
                }
            }
        }
        if transition {
            FD3D12DynamicRHI::transition(list, src, D3D12_RESOURCE_STATE_COPY_SOURCE, state);
        }
        Ok(Self {
            resource,
            pitch,
            row,
            height,
            info,
        })
    }
}

/// Strip the hardware row alignment from a fenced readback heap.
fn read_rows(
    resource: &ID3D12Resource,
    pitch: usize,
    row: usize,
    height: usize,
) -> Result<Vec<u8>, String> {
    let mut pointer = std::ptr::null_mut();
    let mut data = Vec::with_capacity(row * height);
    #[allow(unsafe_code)]
    // SAFETY: The caller allocated pitch times height bytes, waited for the fence and retains the heap.
    unsafe {
        resource
            .Map(0, None, Some(&mut pointer))
            .map_err(|e| format!("Map readback: {e}"))?;
        let bytes = std::slice::from_raw_parts(pointer.cast::<u8>(), pitch * height);
        for line in bytes.chunks_exact(pitch) {
            data.extend_from_slice(&line[..row]);
        }
        resource.Unmap(0, Some(&D3D12_RANGE::default()));
    }
    Ok(data)
}
