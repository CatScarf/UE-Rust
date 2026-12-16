use super::*;

const RESOLUTION: u32 = rhi::FRHIRadianceCacheHistory::GRID_RESOLUTION;
const CLIPMAPS: u32 = rhi::FRHIRadianceCacheHistory::NUM_CLIPMAPS;
const CELLS: u32 = RESOLUTION.pow(3) * CLIPMAPS;
const PROBES: u32 = rhi::FRHIRadianceCacheParameters::MAX_NUM_PROBES;
const SIDE: u32 = 32;
const TRACE_HEADER: u32 = 2 + CELLS + 5 * PROBES + 16 + 2 + 2 * CLIPMAPS + 1 + 1 + 2 * PROBES;
const HEADER: u32 = TRACE_HEADER + 1 + PROBES * SIDE.div_ceil(8).pow(2);
const RAW: u32 = HEADER + PROBES * SIDE * SIDE;
const PLACEMENT: u32 = RAW;

pub(super) struct FTraceSchedule<'a> {
    pub device: &'a ID3D12Device,
    pub textures: &'a render_target::FSceneTextures,
    pub radiosity: Option<(
        &'a base_pass::FBasePass,
        &'a ray_tracing::FRadiosityPipelines,
    )>,
    pub max_trace_distance: f32,
    pub budget: u32,
    pub parameters: rhi::FRHIRadianceCacheParameters,
    pub projection: &'a [[f32; 4]; 4],

    pub capture_sky: bool,
}

impl FTraceSchedule<'_> {
    /// Reuse the traversal constants only in the allocation and filtering passes.
    fn bind_filter(&self, list: &ID3D12GraphicsCommandList) {
        let settings = self.parameters;
        let values = [
            settings.keep_frames,
            u32::from(settings.spatial_filter),
            settings.max_hit_angle.to_bits(),
            settings.new_data_weight.to_bits(),
        ];
        #[allow(unsafe_code)]
        // SAFETY: Words four through seven lie inside the existing twelve-word pass constants.
        unsafe {
            list.SetComputeRoot32BitConstants(14, 4, values.as_ptr().cast(), 4);
        }
    }
}
/// Preserve the eight-word traversal range across cache, radiosity and screen-probe dispatches.
#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters)]
pub(super) struct FLumenHardwareRayTracingParameters {
    max_distance: f32,
    traversal: u32,
    skip_distances: [f32; 2],
    screen_probe_bias: [f32; 2],
    min_surface_cache_distance: f32,
    pullback: f32,
}

impl FLumenHardwareRayTracingParameters {
    /// Resolve the desktop inline path with inlined any-hit self-intersection filtering enabled.
    pub(super) fn new(
        max_distance: f32,
        settings: rhi::FRHILumenRayTracingSettings,
    ) -> Result<Self, String> {
        let [bias, normal_bias, pullback] = settings.screen_probe_bias;
        if !max_distance.is_finite() || max_distance <= 0. {
            return Err(format!("Invalid near-field Lumen range {max_distance}"));
        }
        if !settings
            .skip_distances
            .into_iter()
            .chain(settings.screen_probe_bias)
            .chain([
                settings.min_sample_distance,
                settings.surface_cache_depth_bias,
            ])
            .all(f32::is_finite)
        {
            return Err(format!(
                "Non-finite Lumen ray tracing parameters {settings:?}"
            ));
        }
        let traversal = settings
            .traversal_word(true)
            .map_err(|e| format!("Encode inline Lumen traversal policy: {e}"))?;
        Ok(Self {
            max_distance,
            traversal,
            skip_distances: settings.skip_distances,
            screen_probe_bias: [bias, normal_bias],
            min_surface_cache_distance: settings.min_sample_distance,
            pullback,
        })
    }

    /// Bind the trace constants without overwriting the history-valid word.
    pub(super) fn bind(&self, list: &ID3D12GraphicsCommandList) {
        let bytes = bytemuck::bytes_of(self);
        #[allow(unsafe_code)]
        // SAFETY: The constant range covers eight DWORDs and the API copies the entire slice.
        unsafe {
            list.SetComputeRoot32BitConstants(14, 8, bytes.as_ptr().cast(), 0);
        }
    }
}

/// Keep trace cost and atlas bounds independent from dispatch-mode packing.
#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters)]
struct FRadianceCacheUpdateParameters {
    downsample_distance_from_camera_sq: f32,
    trace_cost_budget: u32,
    max_probes_to_trace: u32,
    persistent_cache: u32,
}

impl FRadianceCacheUpdateParameters {
    /// Decide whether to preserve the sparse indirection independently of the screen history.
    fn new(schedule: &FTraceSchedule<'_>, storage_valid: bool) -> Result<Self, String> {
        let parameters = schedule.parameters;
        let distance = parameters.downsample_distance;
        let squared = distance * distance;
        if !squared.is_finite() {
            return Err(format!(
                "Invalid radiance probe downsample distance {distance}"
            ));
        }
        let resized = !storage_valid || parameters.history.is_none();
        let changed = parameters
            .history
            .is_some_and(|history| history.global_lighting_change);
        let persistent = !resized && !changed && !parameters.force_full_update;
        let [width, height] =
            parameters.temporary_atlas_size_in_probes(schedule.budget, resized, changed);
        let budget = if persistent {
            schedule.budget
        } else {
            u32::MAX
        };
        Ok(Self {
            downsample_distance_from_camera_sq: squared,
            trace_cost_budget: budget.wrapping_mul(4),
            max_probes_to_trace: width * height,
            persistent_cache: u32::from(persistent),
        })
    }
}

/// Describe a physical plane of the persistent directional probe atlas.
#[derive(Clone, Copy)]
enum EProbePlane {
    Radiance,
    Depth,
}

impl EProbePlane {
    /// Preserve the packed irradiance precision and the integer depth flags.
    fn format(self) -> DXGI_FORMAT {
        match self {
            Self::Radiance => DXGI_FORMAT_R11G11B10_FLOAT,
            Self::Depth => DXGI_FORMAT_R16_UINT,
        }
    }

    /// Include the seam texels only in the hardware-filtered plane.
    fn side(self) -> u32 {
        match self {
            Self::Radiance => SIDE + 2 * FProbeAtlas::BORDER,
            Self::Depth => SIDE,
        }
    }

    /// Keep the native atlas row pitch while reserving only the addressable slot rows.
    fn extent(self) -> [u32; 2] {
        [
            FProbeAtlas::COLUMNS * self.side(),
            PROBES.div_ceil(FProbeAtlas::COLUMNS) * self.side(),
        ]
    }

    /// Choose a stable resource label separate from the sparse cache records.
    fn label(self) -> &'static str {
        match self {
            Self::Radiance => "Lumen.RadianceCache.FinalRadianceAtlas",
            Self::Depth => "Lumen.RadianceCache.DepthProbeAtlasTexture",
        }
    }

    /// Describe one typed atlas for hardware sampling.
    fn srv(self) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
        D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: self.format(),
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        }
    }

    /// Expose the single destination level to border fixup.
    fn uav(self) -> D3D12_UNORDERED_ACCESS_VIEW_DESC {
        D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: self.format(),
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_UAV::default(),
            },
        }
    }

    /// Create a persistent storage image for this plane.
    fn allocate(self, rhi: &FD3D12DynamicRHI) -> Result<FD3D12Texture, String> {
        rhi.create_probe_atlas(self.extent(), self.format())
            .map_err(|e| format!("Allocate {}: {e}", self.label()))
    }
}

#[derive(Clone, Copy)]
#[repr(u32)]
pub(super) enum EProbeDispatch {
    Trace,
    Filter,
    Fixup,
    Allocate,
    GenerateTiles,
}

/// Identify which GPU counter became available at this point in the update.
#[derive(Clone, Copy)]
pub(super) enum EProbeSetup {
    Allocated,
    Selected,
    Tiles,
}

impl EProbeSetup {
    /// Select the single-lane setup kernel without changing the view parameters.
    fn mode(self) -> u32 {
        match self {
            Self::Allocated => 0xffff_fffc,
            Self::Selected => 0xffff_fffd,
            Self::Tiles => 0xffff_fffe,
        }
    }

    /// Identify the producer and the indirect consumers in the capture graph.
    fn event(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Allocated => (
                "Scene/Lumen/RadianceCache/SetupAllocatedProbesIndirectArgs",
                &["MaxUpdateBucket"],
            ),
            Self::Selected => (
                "Scene/Lumen/RadianceCache/SetupGenerateProbeTraceTilesIndirectArgs",
                &["ProbeTraceCost"],
            ),
            Self::Tiles => (
                "Scene/Lumen/RadianceCache/SetupTraceFromProbesIndirectArgs",
                &["ProbeTraceTileData"],
            ),
        }
    }
}

impl EProbeDispatch {
    /// Return the byte offset expected by ExecuteIndirect.
    fn offset(self) -> u64 {
        u64::from(self as u32) * std::mem::size_of::<D3D12_DISPATCH_ARGUMENTS>() as u64
    }
}

pub(super) struct FProbeDispatch {
    arguments: ID3D12Resource,
    signature: ID3D12CommandSignature,
}

impl FProbeDispatch {
    const COUNT: u32 = EProbeDispatch::GenerateTiles as u32 + 1;
    const WORDS: u32 = Self::COUNT * 3;
    const NAME: &'static str = "Lumen.RadianceCache.ProbeIndirectArgs";

    /// Reserve GPU-written dispatch records for tracing, spatial filtering and fixup.
    fn new(device: &ID3D12Device) -> Result<Self, String> {
        let arguments = FD3D12DynamicRHI::commit_buffer(
            device,
            Self::WORDS as usize * 4,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT,
        )
        .map_err(|e| format!("Allocate probe dispatch records: {e}"))?;
        let signature = FD3D12DynamicRHI::dispatch_signature(device)
            .map_err(|e| format!("Create cache dispatch signature: {e}"))?;
        Ok(Self {
            arguments,
            signature,
        })
    }

    /// Bind a typed argument UAV only in the setup permutation.
    pub(super) fn install(
        &self,
        device: &ID3D12Device,
        slot: D3D12_CPU_DESCRIPTOR_HANDLE,
        write: bool,
    ) {
        let view = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32_UINT,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV {
                    NumElements: Self::WORDS,
                    ..Default::default()
                },
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: The UAV spans the complete array of tightly packed dispatch records.
        unsafe {
            device.CreateUnorderedAccessView(
                write.then_some(&self.arguments),
                None,
                Some(&view),
                slot,
            );
        }
    }

    /// Consume the completed trace allocator without a CPU readback or queue wait.
    pub(super) fn setup(
        &self,
        list: &ID3D12GraphicsCommandList,
        mut dimensions: [u32; 8],
        stage: EProbeSetup,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let (event, inputs) = stage.event();
        dump.begin(event, inputs);
        FD3D12DynamicRHI::transition(
            list,
            &self.arguments,
            D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        dimensions[7] = stage.mode();
        #[allow(unsafe_code)]
        // SAFETY: Setup uses one group and its first lane owns the argument UAV.
        unsafe {
            list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
            list.Dispatch(1, 1, 1);
        }
        dump.end();
        let result = match stage {
            EProbeSetup::Tiles => {
                dump.buffer(Self::NAME, &self.arguments, "PF_R32_UINT", [3, Self::COUNT])
            }
            _ => Ok(()),
        };
        FD3D12DynamicRHI::transition(
            list,
            &self.arguments,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT,
        );
        result.map_err(|e| format!("Read probe dispatch records: {e}"))
    }

    /// Execute exactly one dispatch, retaining every prebound deferred root parameter.
    pub(super) fn execute(&self, list: &ID3D12GraphicsCommandList, pass: EProbeDispatch) {
        #[allow(unsafe_code)]
        // SAFETY: The pass selects a complete record and setup transitioned the buffer for indirect use.
        unsafe {
            list.ExecuteIndirect(&self.signature, 1, &self.arguments, pass.offset(), None, 0);
        }
    }
}

pub(super) struct FProbeAtlas {
    pub(super) dispatch: FProbeDispatch,
    lighting: FD3D12Texture,
    depth: FD3D12Texture,
}

impl FProbeAtlas {
    const COLUMNS: u32 = 128;
    const BORDER: u32 = 1;
    const PLANES: [EProbePlane; 2] = [EProbePlane::Radiance, EProbePlane::Depth];
    pub(super) const ARGUMENT_SLOT: usize = 2 * Self::PLANES.len();
    pub(super) const DESCRIPTORS: u32 = Self::ARGUMENT_SLOT as u32 + 1;

    /// Pair the bilinear radiance target with the unpadded point-sampled depth target.
    pub(super) fn new(rhi: &FD3D12DynamicRHI) -> Result<Self, String> {
        let lighting = EProbePlane::Radiance
            .allocate(rhi)
            .map_err(|e| format!("Radiance cache color: {e}"))?;
        let depth = EProbePlane::Depth
            .allocate(rhi)
            .map_err(|e| format!("Radiance cache distance: {e}"))?;
        let dispatch = FProbeDispatch::new(&rhi.device)
            .map_err(|e| format!("Create indirect probe commands: {e}"))?;
        Ok(Self {
            lighting,
            depth,
            dispatch,
        })
    }

    /// Select one underlying resource for a typed descriptor or state transition.
    fn resource(&self, plane: EProbePlane) -> &ID3D12Resource {
        match plane {
            EProbePlane::Radiance => &self.lighting.resource,
            EProbePlane::Depth => &self.depth.resource,
        }
    }

    /// Install disjoint read and write bindings so no shader can simultaneously alias both.
    pub(super) fn install(
        &self,
        device: &ID3D12Device,
        mut slot: D3D12_CPU_DESCRIPTOR_HANDLE,
        stride: usize,
        write: bool,
        read: bool,
    ) {
        debug_assert!(!(write && read));
        for plane in Self::PLANES {
            let resource = write.then(|| self.resource(plane));
            let view = plane.uav();
            #[allow(unsafe_code)]
            // SAFETY: The heap reserves consecutive UAV slots for the two texture formats.
            unsafe {
                device.CreateUnorderedAccessView(resource, None, Some(&view), slot);
            }
            slot.ptr += stride;
        }
        for plane in Self::PLANES {
            let resource = read.then(|| self.resource(plane));
            let view = plane.srv();
            #[allow(unsafe_code)]
            // SAFETY: Both texture SRVs follow their UAVs and remain alive until command completion.
            unsafe {
                device.CreateShaderResourceView(resource, Some(&view), slot);
            }
            slot.ptr += stride;
        }
    }

    /// Keep the previous lighting readable until filtering finishes, then switch the source.
    pub(super) fn install_filter_views(
        device: &ID3D12Device,
        temporary: &ID3D12Resource,
        write: D3D12_CPU_DESCRIPTOR_HANDLE,
        mut read: D3D12_CPU_DESCRIPTOR_HANDLE,
        stride: usize,
    ) {
        read.ptr += Self::PLANES.len() * stride;
        let plane = EProbePlane::Radiance;
        #[allow(unsafe_code)]
        // SAFETY: The completed frame fence protects both table ranges during descriptor updates.
        unsafe {
            device.CreateUnorderedAccessView(temporary, None, Some(&plane.uav()), write);
            device.CreateShaderResourceView(temporary, Some(&plane.srv()), read);
        }
    }

    /// Transition both physical planes at the border fixup boundary.
    fn transition(&self, list: &ID3D12GraphicsCommandList, write: bool) {
        let states = [
            D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        ];
        for plane in Self::PLANES {
            FD3D12DynamicRHI::transition(
                list,
                self.resource(plane),
                states[usize::from(!write)],
                states[usize::from(write)],
            );
        }
    }

    /// Export physical texels separately from sparse probe indices and allocation history.
    fn capture(&self, dump: &mut dump_gpu::FDump) -> Result<(), String> {
        for plane in Self::PLANES {
            dump.texture(
                plane.label(),
                self.resource(plane),
                D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
            )
            .map_err(|e| format!("Dump {}: {e}", plane.label()))?;
        }
        Ok(())
    }

    /// Materialize octahedral borders for directional filtering after the temporal blend.
    pub(super) fn fixup_borders(
        &self,
        list: &ID3D12GraphicsCommandList,
        mut dimensions: [u32; 8],
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        dump.begin(
            "Scene/Lumen/RadianceCache/FixupBordersAndGenerateMips",
            &[
                "Lumen.RadianceCache.TempRadianceProbeAtlas",
                "RadianceCacheSource",
                FProbeDispatch::NAME,
            ],
        );
        self.transition(list, true);
        dimensions[7] = 0xffff_ffff;
        #[allow(unsafe_code)]
        // SAFETY: The dispatch covers the padded extent of each allocated slot with 64 lanes per tile.
        unsafe {
            list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
            self.dispatch.execute(list, EProbeDispatch::Fixup);
        }
        self.transition(list, false);
        dump.end();
        self.capture(dump)
            .map_err(|e| format!("Capture radiance atlas: {e}"))
    }
}

pub(super) struct FRadianceCache {
    pipeline: ID3D12PipelineState,
    radiosity_allocator: render_core::render_graph_allocator::FRDGAllocator,
    storage: Option<(ID3D12Resource, usize)>,
    temporary: Option<FD3D12Texture>,
    history_valid: bool,
    previous_cell_size: f32,
}

impl FRadianceCache {
    /// Create the compute permutation for adapters without inline traversal.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        shaders: &FShaderMap,
    ) -> Result<Self, String> {
        let pipeline = uav::compute_pso(device, root, &shaders.radiance_cache)
            .map_err(|e| format!("Create world probe update pipeline: {e}"))?;
        Ok(Self {
            pipeline,
            storage: None,
            temporary: None,
            history_valid: false,
            previous_cell_size: 0.,
            radiosity_allocator: Default::default(),
        })
    }

    /// Select full capacity only for a fresh lattice or a global lighting invalidation.
    pub(super) fn temporary_extent(
        &self,
        parameters: rhi::FRHIRadianceCacheParameters,
        budget: u32,
    ) -> [u32; 2] {
        let resized = !self.history_valid
            || self.previous_cell_size != parameters.clipmaps[0][3]
            || parameters.history.is_none();
        let changed = parameters.history.is_some_and(|h| h.global_lighting_change);
        parameters
            .temporary_atlas_size_in_probes(budget, resized, changed)
            .map(|n| n * SIDE)
    }

    /// Reuse the same transient image while its dispatch capacity remains unchanged.
    pub(super) fn needs_temporary_atlas(&self, extent: [u32; 2]) -> bool {
        self.temporary
            .as_ref()
            .is_none_or(|image| image.desc.extent != extent)
    }

    /// Keep the replacement image alive until its last border read completes.
    pub(super) fn install_temporary_atlas(&mut self, image: FD3D12Texture) {
        self.temporary = Some(image);
    }

    /// Publish only the world grid that survived submission and the view-state commit.
    pub(super) fn complete(&mut self, updated: bool, read_only: bool) {
        self.history_valid = updated && !read_only;
    }
    /// Allocate persistent storage only for views using deferred probe gathering.
    pub(super) fn prepare(
        &mut self,
        device: &ID3D12Device,
        grid: FScreenProbeAtlas,
    ) -> Result<(), String> {
        if grid.capacity - grid.uniform >= 1 << 24 {
            return Err(format!(
                "Adaptive probe index overflow for {:?}",
                grid.tiles
            ));
        }
        let bytes = (PLACEMENT as usize + grid.capacity) * 8;
        if self
            .storage
            .as_ref()
            .is_none_or(|(_, capacity)| *capacity < bytes)
        {
            self.history_valid = false;
            self.storage = Some((
                FD3D12DynamicRHI::commit_buffer(
                    device,
                    bytes,
                    D3D12_HEAP_TYPE_DEFAULT,
                    D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_COMMON,
                )
                .map_err(|e| format!("Allocate {PROBES} radiance probes: {e}"))?,
                bytes,
            ));
        }
        Ok(())
    }

    /// Generate the captured mip chain and filter each roughness level on the GPU.
    fn capture_sky(
        list: &ID3D12GraphicsCommandList,
        textures: &render_target::FSceneTextures,
        mut dimensions: [u32; 8],
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        for pass in render_target::ESkyLightPass::sequence() {
            let name = pass.name();
            let inputs = pass.inputs();
            let [x, y] = pass.groups();
            dump.begin(
                &format!("Scene/SkyLight/{name}"),
                &inputs.iter().map(String::as_str).collect::<Vec<_>>(),
            );
            dimensions[7] = pass.mode();
            textures.begin_sky_pass(list, pass);
            #[allow(unsafe_code)]
            // SAFETY: Each group maps 64 lanes to one padded 8 by 8 face tile.
            unsafe {
                list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
                list.Dispatch(x, y, 1);
            }
            let target = textures.end_sky_pass(list, pass);
            dump.end();
            dump.sky_faces(&name, target, pass.mip())
                .map_err(|e| format!("Capture {name}: {e}"))?;
        }
        textures
            .project_sky_irradiance(list, dimensions, dump)
            .map_err(|e| format!("Integrate diffuse environment: {e}"))?;
        textures.sample_sky(list);
        Ok(())
    }

    /// Record cache allocation and tracing before the screen probe path dispatch.
    pub(super) fn record(
        &mut self,
        list: &ID3D12GraphicsCommandList,
        inline: Option<&ID3D12PipelineState>,
        mut dimensions: [u32; 8],
        grid: FScreenProbeAtlas,
        schedule: FTraceSchedule<'_>,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let tracing = FLumenHardwareRayTracingParameters::new(
            schedule.max_trace_distance,
            schedule.parameters.traversal,
        )
        .map_err(|e| format!("Configure card transport: {e}"))?;
        let cell_size = schedule.parameters.clipmaps[0][3];
        if cell_size <= 0.
            || !schedule
                .parameters
                .clipmaps
                .iter()
                .flatten()
                .copied()
                .all(f32::is_finite)
            || !schedule.parameters.reprojection_radius_scale.is_finite()
            || schedule.parameters.reprojection_radius_scale <= 0.
        {
            return Err("Invalid radiance cache projection".into());
        }
        let valid = self.history_valid && self.previous_cell_size == cell_size;
        self.previous_cell_size = cell_size;
        let update = FRadianceCacheUpdateParameters::new(&schedule, valid)
            .map_err(|e| format!("Build radiance cache allocation policy: {e}"))?;
        tracing.bind(list);
        let temporary = self
            .temporary
            .as_ref()
            .ok_or("Missing radiance filter atlas")?;
        let [width, height] = temporary.desc.extent;
        if width / SIDE * (height / SIDE) != update.max_probes_to_trace {
            return Err(format!(
                "Probe filter extent {width}x{height} disagrees with {} scheduled slots",
                update.max_probes_to_trace
            ));
        }
        let temporary = &temporary.resource;
        let (storage, _) = self
            .storage
            .as_ref()
            .ok_or("Missing radiance cache storage")?;
        FD3D12DynamicRHI::transition(
            list,
            storage,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        #[allow(unsafe_code)]
        // SAFETY: The cache allocation covers every clipmap and trace tile until the graphics fence completes.
        unsafe {
            list.SetPipelineState(inline.unwrap_or(&self.pipeline));
            list.SetComputeRootUnorderedAccessView(5, storage.GetGPUVirtualAddress());
            if schedule.capture_sky || dump.active() {
                Self::capture_sky(list, schedule.textures, dimensions, dump)
                    .map_err(|e| format!("Convolve probe environment: {e}"))?;
            }
            let depth_bias = schedule
                .parameters
                .traversal
                .surface_cache_depth_bias
                .to_bits();
            if let Some((base, pipelines)) = schedule.radiosity {
                // Radiosity takes its range from the card header, freeing the first trace word.
                list.SetComputeRoot32BitConstant(14, depth_bias, 0);
                base.light_radiosity(
                    list,
                    pipelines,
                    tracing.min_surface_cache_distance,
                    &mut self.radiosity_allocator,
                    dump,
                )
                .map_err(|e| format!("Render Lumen radiosity: {e}"))?;
                // Restore cache traversal limits before allocating and tracing probes.
                tracing.bind(list);
                list.SetComputeRoot32BitConstant(14, 0, 8);
                list.SetComputeRoot32BitConstant(14, 0, 11);
                list.SetPipelineState(inline.unwrap_or(&self.pipeline));
            }
            list.SetComputeRoot32BitConstant(14, depth_bias, 10);
            let placement_groups = [(grid.uniform as u32).div_ceil(64), 1];
            let stages = [
                (
                    0u32,
                    "Scene/Lumen/RadianceCache/Prepare",
                    &["PreviousEyeAdaptationBuffer"][..],
                    [
                        CELLS
                            .max((grid.capacity - grid.uniform) as u32)
                            .div_ceil(64),
                        1,
                    ],
                ),
                (
                    11u32,
                    "Scene/Lumen/ScreenProbeGather/AdaptivePlacementMark",
                    &["GBufferA", "SceneDepth", "PrimitiveId"][..],
                    placement_groups,
                ),
                (
                    12u32,
                    "Scene/Lumen/ScreenProbeGather/AdaptivePlacementSpawn",
                    &[
                        "AdaptiveProbePlacementMask",
                        "GBufferA",
                        "SceneDepth",
                        "PrimitiveId",
                    ][..],
                    placement_groups,
                ),
                (
                    13u32,
                    "Scene/Lumen/ScreenProbeGather/CompactAdaptivePlacement",
                    &["AdaptiveProbeSpawnMask"][..],
                    [1, 1],
                ),
                (
                    1u32,
                    "Scene/Lumen/RadianceCache/MarkRadianceProbes",
                    &[
                        "GBufferA",
                        "GBufferB",
                        "SceneDepth",
                        "PrimitiveId",
                        "AdaptiveScreenProbeData",
                    ][..],
                    grid.dispatch(true),
                ),
                (
                    2u32,
                    "Scene/Lumen/RadianceCache/UpdateCacheForUsedProbes",
                    &["MarkedRadianceProbes"][..],
                    [PROBES.div_ceil(64), 1],
                ),
                (
                    3u32,
                    "Scene/Lumen/RadianceCache/AllocateUsedProbes",
                    &["RetainedRadianceProbes"][..],
                    [(RESOLUTION * CLIPMAPS).div_ceil(4), RESOLUTION.div_ceil(4)],
                ),
                (
                    5u32,
                    "Scene/Lumen/RadianceCache/SelectMaxPriorityBucket",
                    &["PriorityHistogram"][..],
                    [1, 1],
                ),
                (
                    6u32,
                    "Scene/Lumen/RadianceCache/AllocateProbeTraces",
                    &["MaxUpdateBucket"][..],
                    [PROBES.div_ceil(64), 1],
                ),
                (
                    9u32,
                    "Scene/Lumen/RadianceCache/GenerateUniformProbeTraceTiles",
                    &["ProbeTraceCost"][..],
                    [PROBES.div_ceil(64), 1],
                ),
                (
                    7u32,
                    "Scene/Lumen/RadianceCache/TraceProbes",
                    &[
                        "ProbeTraceTileData",
                        FProbeDispatch::NAME,
                        "Lumen.SceneFinalLighting",
                        "Lumen.PageTable",
                        "SkyLight.FilteredMip1",
                        "SkyLight.FilteredMip2",
                    ][..],
                    [SIDE * SIDE / 64, PROBES],
                ),
                (
                    8u32,
                    "Scene/Lumen/RadianceCache/FilterProbes",
                    &[
                        "RadianceCacheSource",
                        "Lumen.RadianceCache.FinalRadianceAtlas",
                        FProbeDispatch::NAME,
                    ][..],
                    [SIDE * SIDE / 64, PROBES],
                ),
            ];
            for (phase, event, inputs, groups) in stages {
                dimensions[7] = grid.filter_flags(false) | (phase << 16);
                if phase == 0 {
                    let clipmaps = bytemuck::bytes_of(&schedule.parameters.clipmaps);
                    list.SetComputeRoot32BitConstants(12, 16, clipmaps.as_ptr().cast(), 0);
                    list.SetComputeRoot32BitConstant(
                        14,
                        schedule.parameters.reprojection_radius_scale.to_bits(),
                        0,
                    );
                    list.SetComputeRoot32BitConstant(14, schedule.projection[3][3].to_bits(), 1);
                }
                if matches!(phase, 0 | 3) {
                    list.SetComputeRoot32BitConstants(
                        14,
                        4,
                        bytemuck::bytes_of(&update).as_ptr().cast(),
                        4,
                    );
                }
                if phase == 9 {
                    list.SetComputeRoot32BitConstant(
                        14,
                        schedule.parameters.uniform_trace_tile_level.min(1),
                        0,
                    );
                }
                if phase == 2 {
                    let shifts = schedule
                        .parameters
                        .history
                        .map_or([0; 3], |history| history.packed_shifts());
                    list.SetComputeRoot32BitConstants(14, 3, shifts.as_ptr().cast(), 0);
                }
                list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
                if phase == 7 && inline.is_some() {
                    dump.begin_probe_trace(event, inputs);
                } else {
                    dump.begin(event, inputs);
                }
                if matches!(phase, 2 | 8) {
                    schedule.bind_filter(list);
                }
                match phase {
                    3 => list.Dispatch(groups[0], groups[1], RESOLUTION.div_ceil(4)),
                    6 => schedule
                        .textures
                        .dispatch_cache(list, EProbeDispatch::Allocate),
                    9 => schedule
                        .textures
                        .dispatch_cache(list, EProbeDispatch::GenerateTiles),
                    7 => schedule
                        .textures
                        .dispatch_cache(list, EProbeDispatch::Trace),
                    8 => {
                        schedule
                            .textures
                            .bind_probe_filter(schedule.device, list, temporary);
                        FD3D12DynamicRHI::transition(
                            list,
                            temporary,
                            D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                        );
                        schedule
                            .textures
                            .dispatch_cache(list, EProbeDispatch::Filter);
                        FD3D12DynamicRHI::transition(
                            list,
                            temporary,
                            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                            D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                        );
                    }
                    _ => list.Dispatch(groups[0], groups[1], 1),
                }
                if phase == 0 {
                    list.SetComputeRoot32BitConstants(
                        12,
                        16,
                        schedule.projection.as_ptr().cast(),
                        0,
                    );
                }
                if matches!(phase, 0 | 2 | 9 | 8) {
                    tracing.bind(list);
                }
                dump.end();
                list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
                    },
                    ..Default::default()
                }]);
                if phase == 8 {
                    dump.texture(
                        "Lumen.RadianceCache.TempRadianceProbeAtlas",
                        temporary,
                        D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                    )
                    .map_err(|e| format!("Capture compact radiance filter target: {e}"))?;
                    continue;
                }
                if let 11..=13 = phase {
                    let name = match phase {
                        11 => "AdaptiveProbePlacementMask",
                        12 => "AdaptiveProbeSpawnMask",
                        _ => "AdaptiveScreenProbeData",
                    };
                    dump.placement(name, storage, PLACEMENT as u64 * 8, grid)
                        .map_err(|e| format!("Read back {event}: {e}"))?;
                    continue;
                }
                let (name, words) = match phase {
                    0 => ("RadianceCacheState", 2),
                    1 => ("MarkedRadianceProbes", TRACE_HEADER),
                    2 => ("RetainedRadianceProbes", TRACE_HEADER),
                    3 => ("RadianceCacheAllocation", TRACE_HEADER),

                    5 => ("MaxUpdateBucket", TRACE_HEADER),

                    6 => ("ProbeTraceCost", TRACE_HEADER),
                    9 => ("ProbeTraceTileData", HEADER),
                    7 => ("RadianceCacheSource", RAW),
                    _ => return Err(format!("Unknown cache update phase {phase}")),
                };
                dump.buffer(name, storage, "RadianceCache", [words, 1])
                    .map_err(|e| format!("Read back {event}: {e}"))?;
                let setup = match phase {
                    5 => EProbeSetup::Allocated,
                    6 => EProbeSetup::Selected,
                    9 => EProbeSetup::Tiles,
                    _ => continue,
                };
                schedule
                    .textures
                    .setup_probe_indirect_args(list, dimensions, setup, dump)
                    .map_err(|e| format!("Schedule probe work after {event}: {e}"))?;
            }
            schedule
                .textures
                .fixup_probe_borders(list, dimensions, dump)
                .map_err(|e| format!("Resolve directional probe textures: {e}"))?;
            FD3D12DynamicRHI::transition(
                list,
                storage,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
            list.SetComputeRootShaderResourceView(8, storage.GetGPUVirtualAddress());
        }
        Ok(())
    }
}
