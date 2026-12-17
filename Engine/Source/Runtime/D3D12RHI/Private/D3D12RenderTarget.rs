use super::*;

pub(super) struct FSceneTextures {
    pub color: resolve::FPackedSceneColor,
    pub(super) shadow: Option<shadow_depth::FShadowDepthAtlas>,
    pub(super) images: [ID3D12Resource; 10],
    sky_view: Option<ID3D12Resource>,
    pub(super) color_grading: ID3D12Resource,
    pub(super) display_extent: [u32; 2],
    pub(super) tonemap: ID3D12Resource,
    pub(super) fxaa: ID3D12Resource,
    pub(super) overlay: ID3D12Resource,
    pub(super) editor_depth: ID3D12Resource,
    pub(super) composite: ID3D12Resource,
    pub(super) view_family: ID3D12Resource,
    pub(super) family_extent: [u32; 2],
    sky_capture: FSkyLightCapture,
    probe_atlas: radiance_cache::FProbeAtlas,
    pub(super) depth: ID3D12Resource,
    pub(super) custom_depth: ID3D12Resource,
    custom_dsv: D3D12_CPU_DESCRIPTOR_HANDLE,
    translucent_dsv: D3D12_CPU_DESCRIPTOR_HANDLE,
    pub(super) near_clip: f32,
    selection_dsv: D3D12_CPU_DESCRIPTOR_HANDLE,
    _selection_depth: ID3D12Resource,
    rtv: ID3D12DescriptorHeap,
    dsv: ID3D12DescriptorHeap,
    srv: ID3D12DescriptorHeap,
    rtv_stride: usize,
    srv_stride: u64,
    surface_cache: Option<[ID3D12Resource; 13]>,
    radiosity_hit_distance: Option<ID3D12Resource>,
    compressed_surface_cache: bool,
    light_tables_key: Option<(bool, bool, Option<u64>)>,
    post_process_textures_key: Option<[Option<(u64, bool)>; 2]>,
    ambient_cubemaps_key: Option<[Option<u64>; 4]>,
}

/// Retain seven diffuse polynomial vectors and one average brightness vector.
struct FSkyIrradianceEnvironmentMap {
    coefficients: ID3D12Resource,
}

impl FSkyIrradianceEnvironmentMap {
    const COUNT: u32 = 8;
    const STRIDE: u32 = std::mem::size_of::<[f32; 4]>() as u32;

    /// Allocate storage shared between the reduction and deferred shading.
    fn new(device: &ID3D12Device) -> Result<Self, String> {
        let coefficients = FD3D12DynamicRHI::commit_buffer(
            device,
            (Self::COUNT * Self::STRIDE) as usize,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        )
        .map_err(|e| format!("Allocate sky SH coefficients: {e}"))?;
        Ok(Self { coefficients })
    }

    /// Describe the read-only three-band diffuse polynomial.
    fn srv() -> D3D12_SHADER_RESOURCE_VIEW_DESC {
        D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_UNKNOWN,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV {
                    NumElements: Self::COUNT,
                    StructureByteStride: Self::STRIDE,
                    ..Default::default()
                },
            },
        }
    }

    /// Describe the structured output of the single-group reduction.
    fn uav() -> D3D12_UNORDERED_ACCESS_VIEW_DESC {
        D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_UNKNOWN,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV {
                    NumElements: Self::COUNT,
                    StructureByteStride: Self::STRIDE,
                    ..Default::default()
                },
            },
        }
    }

    /// Keep SRV and UAV access mutually exclusive in every sky table.
    fn install(
        device: &ID3D12Device,
        map: Option<&Self>,
        table: u32,
        mut slot: D3D12_CPU_DESCRIPTOR_HANDLE,
        stride: usize,
    ) {
        let resource = map.map(|m| &m.coefficients);
        let input = resource.filter(|_| table == FSkyLightCapture::SAMPLE_TABLE);
        let output = resource.filter(|_| table == FSkyLightCapture::IRRADIANCE_TABLE);
        #[allow(unsafe_code)]
        // SAFETY: Both structured descriptors fit the final two slots of this immutable table.
        unsafe {
            device.CreateUnorderedAccessView(output, None, Some(&Self::uav()), slot);
            slot.ptr += stride;
            device.CreateShaderResourceView(input, Some(&Self::srv()), slot);
        }
    }

    /// Project a 16-texel cube footprint onto the three-band basis using one 8 by 8 group.
    fn project(
        &self,
        list: &ID3D12GraphicsCommandList,
        mut dimensions: [u32; 8],
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let mip = FSkyLightCapture::SIDE.ilog2() - 16u32.ilog2();
        let source = ESkyLightPass::Convolve(mip).name();
        dump.begin(
            "Scene/SkyLight/ComputeSkyEnvMapDiffuseIrradianceCS",
            &[&source],
        );
        FD3D12DynamicRHI::transition(
            list,
            &self.coefficients,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        dimensions[7] = (14 << 16) | (mip << 20) | (1 << 31);
        #[allow(unsafe_code)]
        // SAFETY: All 64 threads share the same projection mode and output buffer.
        unsafe {
            list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
            list.Dispatch(1, 1, 1);
        }
        dump.end();
        let result = dump.buffer(
            "SkyIrradianceEnvironmentMap",
            &self.coefficients,
            "PF_A32B32G32R32F",
            [Self::COUNT, 1],
        );
        FD3D12DynamicRHI::transition(
            list,
            &self.coefficients,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        result.map_err(|e| format!("Capture sky irradiance projection: {e}"))
    }
}

/// Retain the capture and convolved cubemaps for probes and surface lighting.
struct FSkyLightCapture {
    source: FD3D12Texture,
    convolved: FD3D12Texture,
    irradiance: Option<FSkyIrradianceEnvironmentMap>,
}

#[derive(Clone, Copy)]
pub(super) enum ESkyLightPass {
    Capture,
    Downsample(u32),
    Convolve(u32),
}

impl ESkyLightPass {
    /// Return the destination level in the selected texture.
    pub(super) fn mip(self) -> u32 {
        match self {
            Self::Capture => 0,
            Self::Downsample(mip) | Self::Convolve(mip) => mip,
        }
    }

    /// Reserve immutable descriptor ranges for every dispatch in the submitted frame.
    fn table(self) -> u32 {
        match self {
            Self::Capture => 0,
            Self::Downsample(mip) => mip,
            Self::Convolve(mip) => FSkyLightCapture::LEVELS + mip,
        }
    }

    /// Identify the producer in the resource graph.
    pub(super) fn name(self) -> String {
        let prefix = match self {
            Self::Capture | Self::Downsample(_) => "Source",
            Self::Convolve(_) => "Filtered",
        };
        format!("SkyLight.{prefix}Mip{}", self.mip())
    }

    /// Enumerate exactly the mip levels visible to the input view.
    pub(super) fn inputs(self) -> Vec<String> {
        match self {
            Self::Capture => vec![
                "SkyAtmosphere.RealTimeSkyCapViewLut".into(),
                "SkyAtmosphere.TransmittanceLut".into(),
                "SkyAtmosphere.MultiScatteredLuminanceLut".into(),
            ],
            Self::Downsample(mip) => vec![format!("SkyLight.SourceMip{}", mip - 1)],
            Self::Convolve(_) => (0..FSkyLightCapture::LEVELS)
                .map(|i| format!("SkyLight.SourceMip{i}"))
                .collect(),
        }
    }

    /// Encode the existing cache kernel selector without changing the trace constants.
    pub(super) fn mode(self) -> u32 {
        let phase = if matches!(self, Self::Convolve(_)) {
            15
        } else {
            14
        };
        (phase << 16) | (self.mip() << 20)
    }

    /// Return the number of output texels along one edge.
    pub(super) fn side(self) -> u32 {
        FSkyLightCapture::SIDE >> self.mip()
    }

    /// Pack six separately padded faces along the horizontal dispatch dimension.
    pub(super) fn groups(self) -> [u32; 2] {
        let edge = self.side().div_ceil(8);
        [6 * edge, edge]
    }

    /// Schedule the full source chain before any GGX convolution.
    pub(super) fn sequence() -> impl Iterator<Item = Self> {
        std::iter::once(Self::Capture)
            .chain((1..FSkyLightCapture::LEVELS).map(Self::Downsample))
            .chain((0..FSkyLightCapture::LEVELS).map(Self::Convolve))
    }
}

impl FSkyLightCapture {
    const SIDE: u32 = 128;
    const LEVELS: u32 = Self::SIDE.ilog2() + 1;
    const IRRADIANCE_TABLE: u32 = 2 * Self::LEVELS;
    const SETUP_TABLE: u32 = Self::IRRADIANCE_TABLE + 1;
    const FILTER_TABLE: u32 = Self::SETUP_TABLE + 1;
    const FIXUP_TABLE: u32 = Self::FILTER_TABLE + 1;
    const SAMPLE_TABLE: u32 = Self::FIXUP_TABLE + 1;
    const BASE: u32 = FSceneTextures::LENS_FLARE_SLOT + 1;
    const GBUFFER_COUNT: u32 = FSceneTextures::SAMPLED.len() as u32 + 1;
    const TABLE_SIZE: u32 = Self::GBUFFER_COUNT + 4 + radiance_cache::FProbeAtlas::DESCRIPTORS;
    const HEAP_SIZE: u32 = Self::BASE + Self::TABLE_SIZE * (Self::SAMPLE_TABLE + 1);

    /// Keep the filtered texture separate so every source level stays readable during convolution.
    fn new(rhi: &FD3D12DynamicRHI) -> Result<Self, String> {
        let source = rhi
            .create_sky_cube(Self::SIDE)
            .map_err(|e| format!("Sky capture target: {e}"))?;
        let convolved = rhi
            .create_sky_cube(Self::SIDE)
            .map_err(|e| format!("Sky specular target: {e}"))?;
        let irradiance = rhi
            .sky_view_pipeline
            .as_ref()
            .map(|_| FSkyIrradianceEnvironmentMap::new(&rhi.device))
            .transpose()
            .map_err(|e| format!("Create sky irradiance map: {e}"))?;
        Ok(Self {
            source,
            convolved,
            irradiance,
        })
    }

    /// Locate the seven deferred inputs followed by the cube SRV and array UAV.
    fn offset(table: u32) -> u64 {
        debug_assert!(table <= Self::SAMPLE_TABLE);
        u64::from(Self::BASE + table * Self::TABLE_SIZE)
    }

    /// Select the sky texture written by a capture pass.
    fn output(&self, pass: ESkyLightPass) -> &ID3D12Resource {
        match pass {
            ESkyLightPass::Capture | ESkyLightPass::Downsample(_) => &self.source.resource,
            ESkyLightPass::Convolve(_) => &self.convolved.resource,
        }
    }

    /// Expose one source level for downsampling or the complete chain for explicit LOD sampling.
    fn input(&self, pass: Option<ESkyLightPass>) -> (Option<&ID3D12Resource>, u32, u32) {
        match pass {
            Some(ESkyLightPass::Capture) => (None, 0, 1),
            Some(ESkyLightPass::Downsample(level)) => (Some(&self.source.resource), level - 1, 1),
            Some(ESkyLightPass::Convolve(_)) => (Some(&self.source.resource), 0, Self::LEVELS),
            None => (Some(&self.convolved.resource), 0, Self::LEVELS),
        }
    }

    /// Build a cube view whose relative mip zero can refer to any captured level.
    fn srv(first: u32, count: u32) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
        D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R11G11B10_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURECUBE,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                TextureCube: D3D12_TEXCUBE_SRV {
                    MostDetailedMip: first,
                    MipLevels: count,
                    ResourceMinLODClamp: 0.,
                },
            },
        }
    }

    /// Address one destination mip across all six cube slices.
    fn uav(mip: u32) -> D3D12_UNORDERED_ACCESS_VIEW_DESC {
        D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R11G11B10_FLOAT,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2DARRAY,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture2DArray: D3D12_TEX2D_ARRAY_UAV {
                    MipSlice: mip,
                    ArraySize: 6,
                    ..Default::default()
                },
            },
        }
    }

    /// Install typed null descriptors for unused inputs and outputs on binding tier one.
    fn install(
        &self,
        device: &ID3D12Device,
        pass: Option<ESkyLightPass>,
        mut slot: D3D12_CPU_DESCRIPTOR_HANDLE,
        stride: usize,
    ) {
        let (input, first, count) = self.input(pass);
        let output = pass.map(|p| self.output(p));
        let srv = Self::srv(first, count);
        let uav = Self::uav(pass.map_or(0, ESkyLightPass::mip));
        #[allow(unsafe_code)]
        // SAFETY: Both slots are reserved in the scene heap and all referenced views outlive submission.
        unsafe {
            device.CreateShaderResourceView(input, Some(&srv), slot);
            slot.ptr += stride;
            device.CreateUnorderedAccessView(output, None, Some(&uav), slot);
        }
    }

    /// Transition all slices of one level while leaving the previous mip readable.
    fn transition(&self, list: &ID3D12GraphicsCommandList, pass: ESkyLightPass, write: bool) {
        let states = [
            D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        ];
        for face in 0..6 {
            FD3D12DynamicRHI::transition_subresource(
                list,
                self.output(pass),
                face * Self::LEVELS + pass.mip(),
                states[usize::from(!write)],
                states[usize::from(write)],
            );
        }
    }
}

impl FSceneTextures {
    const GRADING_SLOT: u32 = 55;
    const DISPLAY_SLOT: u32 = Self::GRADING_SLOT + 2;
    const RADIOSITY_HIT_SLOT: u32 = Self::DISPLAY_SLOT + 8;
    const EDITOR_DEPTH_SLOT: u32 = Self::RADIOSITY_HIT_SLOT + 2;
    const LTC_MAT_SLOT: u32 = Self::EDITOR_DEPTH_SLOT + 1;
    const LTC_AMP_SLOT: u32 = Self::LTC_MAT_SLOT + 1;
    const IES_ATLAS_SLOT: u32 = Self::LTC_AMP_SLOT + 1;
    const GRADING_LUT_2D_SLOT: u32 = Self::IES_ATLAS_SLOT + 1;
    const BLOOM_DIRT_MASK_SLOT: u32 = Self::GRADING_LUT_2D_SLOT + 1;
    const AMBIENT_CUBEMAP_SLOT: u32 = Self::BLOOM_DIRT_MASK_SLOT + 1;
    const LENS_FLARE_SLOT: u32 = Self::AMBIENT_CUBEMAP_SLOT + 4;

    /// Publish compute output and shader inputs in the shared deferred descriptor heap.
    fn init_display_views(&self, device: &ID3D12Device) {
        let mut depth_srv = Self::depth_view();
        depth_srv.Format = DXGI_FORMAT_R32_FLOAT;
        #[allow(unsafe_code)]
        // SAFETY: All display descriptors refer to single-mip images retained by the scene.
        unsafe {
            let base = self.srv.GetCPUDescriptorHandleForHeapStart();
            let mut slot = base;
            let stride = self.srv_stride as usize;
            slot.ptr += Self::DISPLAY_SLOT as usize * stride;
            device.CreateShaderResourceView(&self.tonemap, None, slot);
            slot.ptr += stride;
            device.CreateShaderResourceView(&self.fxaa, None, slot);
            slot.ptr += stride;
            device.CreateUnorderedAccessView(&self.tonemap, None, None, slot);
            device.CreateRenderTargetView(&self.fxaa, None, self.fxaa_target());
            slot.ptr += stride;
            device.CreateShaderResourceView(&self.composite, None, slot);
            slot.ptr += stride;
            device.CreateUnorderedAccessView(&self.composite, None, None, slot);
            slot.ptr += stride;
            device.CreateShaderResourceView(&self.overlay, None, slot);
            slot.ptr += stride;
            device.CreateUnorderedAccessView(&self.overlay, None, None, slot);
            device.CreateRenderTargetView(&self.view_family, None, self.family_target());
            slot.ptr += stride;
            device.CreateShaderResourceView(&self.images[Self::MODULATION], None, slot);
            let mut editor_slot = base;
            editor_slot.ptr += Self::EDITOR_DEPTH_SLOT as usize * stride;
            device.CreateShaderResourceView(&self.editor_depth, Some(&depth_srv), editor_slot);
            device.CreateRenderTargetView(&self.editor_depth, None, self.editor_depth_target());
        }
    }

    /// Return the screen pass input without disturbing the compute root tables.
    pub(super) fn tonemap_view(&self) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        #[allow(unsafe_code)]
        // SAFETY: The view remains in the bound shader-visible heap until frame completion.
        let mut slot = unsafe { self.srv.GetGPUDescriptorHandleForHeapStart() };
        slot.ptr += u64::from(Self::DISPLAY_SLOT) * self.srv_stride;
        slot
    }

    /// Use a pair of packed pixels per shader element and an aligned texture-copy footprint.
    pub(super) fn output_pitch(width: u32) -> u32 {
        (4 * width).next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT)
    }

    /// Bind the composed scene as the spatial upscaler input.
    pub(super) fn composite_view(&self) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        let mut view = self.tonemap_view();
        view.ptr += 3 * self.srv_stride;
        view
    }

    /// Select the output attachment at the viewport's native resolution.
    pub(super) fn family_target(&self) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        self.target(Self::FORMATS.len() + 2)
    }

    /// Select the single-sample resolved depth target for editor primitive occlusion.
    pub(super) fn editor_depth_target(&self) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        self.target(Self::FORMATS.len() + 3)
    }

    /// Select the render target following the geometry and selection attachments.
    pub(super) fn fxaa_target(&self) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        self.target(Self::FORMATS.len() + 1)
    }

    /// Return post-process imports to their initial state at the graph boundary.
    pub(super) fn release_display(
        &self,
        list: &ID3D12GraphicsCommandList,
        filtered: bool,
        upscale: bool,
    ) {
        let compute = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let graphics = D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE;
        let target = D3D12_RESOURCE_STATE_RENDER_TARGET;
        FD3D12DynamicRHI::transition(list, &self.overlay, compute, target);
        FD3D12DynamicRHI::transition(
            list,
            &self.composite,
            if upscale {
                graphics
            } else {
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS
            },
            target,
        );
        if upscale {
            FD3D12DynamicRHI::transition(
                list,
                &self.view_family,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
                target,
            );
        }
        FD3D12DynamicRHI::transition(
            list,
            &self.tonemap,
            if filtered { graphics } else { compute },
            target,
        );
        if filtered {
            FD3D12DynamicRHI::transition(list, &self.fxaa, compute, target);
        }
    }

    /// Allocate a packed volume for hardware trilinear display lookup.
    fn create_grading_lut(device: &ID3D12Device) -> Result<ID3D12Resource, String> {
        let side = rhi::FRHIColorGradingParameters::LUT_SIZE;
        let props = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D,
            Width: side.into(),
            Height: side,
            DepthOrArraySize: side as u16,
            MipLevels: 1,
            Format: DXGI_FORMAT_R10G10B10A2_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut texture = None;
        #[allow(unsafe_code)]
        // SAFETY: The single mip supports typed UAV stores and has no optimized clear value.
        unsafe {
            device.CreateCommittedResource(
                &props,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                None,
                &mut texture,
            )
        }
        .map_err(|e| format!("Allocate color grading LUT: {e}"))?;
        texture.ok_or_else(|| "No color grading resource returned".into())
    }

    /// Place both volume views at the end of the deferred compute descriptor range.
    fn init_grading_views(&self, device: &ID3D12Device) {
        let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R10G10B10A2_UNORM,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE3D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture3D: D3D12_TEX3D_SRV {
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        };
        let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: srv.Format,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE3D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture3D: D3D12_TEX3D_UAV {
                    WSize: rhi::FRHIColorGradingParameters::LUT_SIZE,
                    ..Default::default()
                },
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: Both reserved slots belong to the scene heap and cover all slices of the live volume.
        unsafe {
            let mut dst = self.srv.GetCPUDescriptorHandleForHeapStart();
            dst.ptr += Self::GRADING_SLOT as usize * self.srv_stride as usize;
            device.CreateShaderResourceView(&self.color_grading, Some(&srv), dst);
            dst.ptr += self.srv_stride as usize;
            device.CreateUnorderedAccessView(&self.color_grading, None, Some(&uav), dst);
        }
    }
    /// Serialize dependent atomics and tile reads without leaving unordered access state.
    fn order(list: &ID3D12GraphicsCommandList) {
        let barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
            },
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: A null UAV resource orders all outstanding writes on this command list.
        unsafe {
            list.ResourceBarrier(&[barrier]);
        }
    }

    /// Recreate the deferred inputs in each table without copying from a shader-visible heap.
    fn init_sky_tables(&self, device: &ID3D12Device) {
        let stride = self.srv_stride as usize;
        let capture = ESkyLightPass::sequence().map(|pass| (pass.table(), Some(pass)));
        let resolve = [
            (FSkyLightCapture::IRRADIANCE_TABLE, None),
            (FSkyLightCapture::SETUP_TABLE, None),
            (FSkyLightCapture::FILTER_TABLE, None),
            (FSkyLightCapture::FIXUP_TABLE, None),
            (FSkyLightCapture::SAMPLE_TABLE, None),
        ];
        for (table, pass) in capture.chain(resolve) {
            #[allow(unsafe_code)]
            // SAFETY: Each table owns disjoint descriptors in a freshly allocated scene heap.
            let mut slot = unsafe { self.srv.GetCPUDescriptorHandleForHeapStart() };
            slot.ptr += FSkyLightCapture::offset(table) as usize * stride;
            for index in Self::SAMPLED {
                let mut view = Self::depth_view();
                view.Format = Self::FORMATS[index];
                #[allow(unsafe_code)]
                // SAFETY: Attachment formats and slots match the deferred GBuffer layout.
                unsafe {
                    device.CreateShaderResourceView(&self.images[index], Some(&view), slot);
                }
                slot.ptr += stride;
            }
            #[allow(unsafe_code)]
            // SAFETY: The depth SRV occupies the last read-only GBuffer slot.
            unsafe {
                device.CreateShaderResourceView(&self.depth, Some(&Self::depth_view()), slot);
            }
            slot.ptr += stride;
            self.sky_capture.install(device, pass, slot, stride);
            slot.ptr += stride * 2;
            FSkyIrradianceEnvironmentMap::install(
                device,
                self.sky_capture.irradiance.as_ref(),
                table,
                slot,
                stride,
            );
            slot.ptr += 2 * stride;
            self.probe_atlas.install(
                device,
                slot,
                stride,
                table == FSkyLightCapture::FIXUP_TABLE,
                matches!(
                    table,
                    FSkyLightCapture::SAMPLE_TABLE | FSkyLightCapture::FILTER_TABLE
                ),
            );
            slot.ptr += stride * radiance_cache::FProbeAtlas::ARGUMENT_SLOT;
            self.probe_atlas
                .dispatch
                .install(device, slot, table == FSkyLightCapture::SETUP_TABLE);
        }
    }

    /// Switch the cube pair without consuming another root signature DWORD.
    fn bind_sky_table(&self, list: &ID3D12GraphicsCommandList, table: u32) {
        #[allow(unsafe_code)]
        // SAFETY: The scene heap is bound and the selected range is immutable for this submission.
        unsafe {
            let mut handle = self.srv.GetGPUDescriptorHandleForHeapStart();
            handle.ptr += FSkyLightCapture::offset(table) * self.srv_stride;
            list.SetComputeRootDescriptorTable(7, handle);
        }
    }

    /// Bind the next writable level with its non-overlapping input cube.
    pub(super) fn begin_sky_pass(&self, list: &ID3D12GraphicsCommandList, pass: ESkyLightPass) {
        self.sky_capture.transition(list, pass, true);
        self.bind_sky_table(list, pass.table());
    }

    /// Publish the mip for later dispatches and optional readback.
    pub(super) fn end_sky_pass(
        &self,
        list: &ID3D12GraphicsCommandList,
        pass: ESkyLightPass,
    ) -> &ID3D12Resource {
        self.sky_capture.transition(list, pass, false);
        self.sky_capture.output(pass)
    }

    /// Point filtering at the previous atlas and border fixup at the compact result.
    pub(super) fn bind_probe_filter(
        &self,
        device: &ID3D12Device,
        list: &ID3D12GraphicsCommandList,
        temporary: &ID3D12Resource,
    ) {
        let stride = self.srv_stride as usize;
        let slot = |table| {
            #[allow(unsafe_code)]
            // SAFETY: All sky tables use the same descriptor layout in the live scene heap.
            let mut handle = unsafe { self.srv.GetCPUDescriptorHandleForHeapStart() };
            let offset = FSkyLightCapture::offset(table) as usize
                + FSkyLightCapture::GBUFFER_COUNT as usize
                + 4;
            handle.ptr += offset * stride;
            handle
        };
        radiance_cache::FProbeAtlas::install_filter_views(
            device,
            temporary,
            slot(FSkyLightCapture::FILTER_TABLE),
            slot(FSkyLightCapture::FIXUP_TABLE),
            stride,
        );
        self.bind_sky_table(list, FSkyLightCapture::FILTER_TABLE);
    }

    /// Derive the indirect dispatch sizes after the sparse priority queue closes.
    pub(super) fn setup_probe_indirect_args(
        &self,
        list: &ID3D12GraphicsCommandList,
        dimensions: [u32; 8],
        stage: radiance_cache::EProbeSetup,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        self.bind_sky_table(list, FSkyLightCapture::SETUP_TABLE);
        self.probe_atlas
            .dispatch
            .setup(list, dimensions, stage, dump)
            .map_err(|e| format!("Set up cache dispatches: {e}"))?;
        self.sample_sky(list);
        Ok(())
    }

    /// Run the requested kernel for the compact list of allocated probe traces.
    pub(super) fn dispatch_cache(
        &self,
        list: &ID3D12GraphicsCommandList,
        pass: radiance_cache::EProbeDispatch,
    ) {
        self.probe_atlas.dispatch.execute(list, pass);
    }

    /// Switch from temporary cache lighting to the read-only hardware sampling layout.
    pub(super) fn fixup_probe_borders(
        &self,
        list: &ID3D12GraphicsCommandList,
        dimensions: [u32; 8],
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        self.bind_sky_table(list, FSkyLightCapture::FIXUP_TABLE);
        self.probe_atlas
            .fixup_borders(list, dimensions, dump)
            .map_err(|e| format!("Generate final probe atlas: {e}"))?;
        self.sample_sky(list);
        Ok(())
    }

    /// Integrate the filtered sky only when the mounted projection permutation is available.
    pub(super) fn project_sky_irradiance(
        &self,
        list: &ID3D12GraphicsCommandList,
        dimensions: [u32; 8],
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        if let Some(map) = self.sky_capture.irradiance.as_ref() {
            self.bind_sky_table(list, FSkyLightCapture::IRRADIANCE_TABLE);
            map.project(list, dimensions, dump)
                .map_err(|e| format!("Project convolved sky: {e}"))?;
        }
        Ok(())
    }

    /// Expose the convolved sky reflection cubemap resource for BasePass environment samples.
    pub(super) fn sky_cubemap(&self) -> &ID3D12Resource {
        &self.sky_capture.convolved.resource
    }

    /// Expose the full convolved cubemap SRV descriptor for dynamic material descriptor tables.
    pub(super) fn sky_cube_view() -> D3D12_SHADER_RESOURCE_VIEW_DESC {
        FSkyLightCapture::srv(0, FSkyLightCapture::LEVELS)
    }

    /// Expose the complete filtered pyramid to subsequent lighting passes.
    pub(super) fn sample_sky(&self, list: &ID3D12GraphicsCommandList) {
        self.bind_sky_table(list, FSkyLightCapture::SAMPLE_TABLE);
    }

    const SKY_VIEW_EXTENT: [u32; 2] = [192, 104];
    pub(super) const DEFERRED: [usize; 6] = [0, 1, 2, 5, Self::CUSTOM_DATA, Self::PRIMITIVE_ID];
    const PRIMITIVE_ID: usize = 4;
    const CUSTOM_DATA: usize = 8;
    pub(super) const SAMPLED: [usize; 6] = [0, 1, 2, 5, 6, 7];
    pub(super) const SELECTION: usize = 7;
    pub(super) const TRANSLUCENCY: usize = 6;
    pub(super) const MODULATION: usize = 9;
    pub(super) const FORMATS: [DXGI_FORMAT; 10] = [
        DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        DXGI_FORMAT_R32_FLOAT,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R32_FLOAT,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
    ];

    /// Allocate an attachment that never receives compute writes.
    fn image(
        device: &ID3D12Device,
        size: [u32; 2],
        format: DXGI_FORMAT,
    ) -> Result<ID3D12Resource, String> {
        Self::create_image(
            device,
            size,
            format,
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        )
        .map_err(|e| format!("Allocate render target: {e}"))
    }

    /// Preserve typed UAV access for persistent lighting and typeless display views.
    fn create_image(
        device: &ID3D12Device,
        [width, height]: [u32; 2],
        format: DXGI_FORMAT,
        flags: D3D12_RESOURCE_FLAGS,
    ) -> Result<ID3D12Resource, String> {
        let storage = if format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB {
            DXGI_FORMAT_R8G8B8A8_TYPELESS
        } else {
            format
        };
        let props = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: width.into(),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: storage,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: flags,
            ..Default::default()
        };
        Self::commit_image(device, &props, &desc, D3D12_RESOURCE_STATE_RENDER_TARGET)
            .map_err(|e| format!("Create GBuffer target {format:?}: {e}"))
    }

    /// Commit a 2D texture resource in an explicit initial D3D12 resource state.
    fn commit_image(
        device: &ID3D12Device,
        props: &D3D12_HEAP_PROPERTIES,
        desc: &D3D12_RESOURCE_DESC,
        state: D3D12_RESOURCE_STATES,
    ) -> Result<ID3D12Resource, String> {
        let mut image = None;
        #[allow(unsafe_code)]
        // SAFETY: The caller has checked the dimensions and owns the output resource.
        unsafe {
            device.CreateCommittedResource(
                props,
                D3D12_HEAP_FLAG_NONE,
                desc,
                state,
                None,
                &mut image,
            )
        }
        .map_err(|e| format!("Commit image: {e}"))?;
        image.ok_or_else(|| "Missing committed image".into())
    }

    /// Allocate the resolved single-sample editor depth attachment in compute SRV state.
    fn create_editor_depth(
        device: &ID3D12Device,
        [width, height]: [u32; 2],
    ) -> Result<ID3D12Resource, String> {
        let props = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: width.into(),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        Self::commit_image(
            device,
            &props,
            &desc,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        )
        .map_err(|e| format!("Allocate resolved editor depth: {e}"))
    }

    /// Allocate the legacy GBuffer A/B/C targets, a scalar display conversion and shared depth.
    pub(super) fn new(
        rhi: &FD3D12DynamicRHI,
        size: [u32; 2],
        family_extent: [u32; 2],
    ) -> Result<Self, String> {
        let device = &rhi.device;
        let display_extent = size.map(|n| n.next_multiple_of(8));
        let format = DXGI_FORMAT_R10G10B10A2_UNORM;
        let target = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        let tonemap = Self::create_image(
            device,
            display_extent,
            format,
            target | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        )
        .map_err(|e| format!("Allocate packed tone output: {e}"))?;
        let overlay = Self::create_image(
            device,
            display_extent,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
            target | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        )
        .map_err(|e| format!("Create linear overlay: {e}"))?;
        let editor_depth = Self::create_editor_depth(device, size)
            .map_err(|e| format!("Create editor resolved depth: {e}"))?;
        let composite = Self::create_image(
            device,
            display_extent,
            format,
            target | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        )
        .map_err(|e| format!("Allocate authoring composite: {e}"))?;
        let view_family = Self::create_image(device, family_extent, format, target)
            .map_err(|e| format!("Allocate output viewport: {e}"))?;
        let fxaa = Self::create_image(device, display_extent, format, target)
            .map_err(|e| format!("Allocate FXAA output: {e}"))?;
        let color = resolve::FPackedSceneColor::new(rhi, size)
            .map_err(|e| format!("GBuffer scene color: {e}"))?;
        let selection_depth = hit_proxy::FSelectionTargets::depth(device, size)
            .map_err(|e| format!("Editor depth: {e}"))?;
        let depth =
            hit_proxy::FSelectionTargets::depth_texture(device, size, DXGI_FORMAT_R32_TYPELESS)
                .map_err(|e| format!("GBuffer depth: {e}"))?;
        let custom_depth =
            hit_proxy::FSelectionTargets::depth_texture(device, size, DXGI_FORMAT_R24G8_TYPELESS)
                .map_err(|e| format!("Custom depth: {e}"))?;
        let heap = |kind, count, flags| -> Result<ID3D12DescriptorHeap, String> {
            let desc = D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: count,
                Flags: flags,
                NodeMask: 0,
            };
            #[allow(unsafe_code)]
            // SAFETY: Counts match the view arrays and only the SRV table is shader-visible.
            unsafe { device.CreateDescriptorHeap(&desc) }
                .map_err(|e| format!("Create GBuffer heap: {e}"))
        };
        let rtv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            Self::FORMATS.len() as u32 + 4,
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
        )
        .map_err(|e| format!("GBuffer RTV: {e}"))?;
        let dsv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
            4,
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
        )
        .map_err(|e| format!("GBuffer DSV: {e}"))?;
        let srv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            FSkyLightCapture::HEAP_SIZE,
            D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
        )
        .map_err(|e| format!("GBuffer SRV: {e}"))?;
        let [
            a,
            b,
            c,
            display,
            primitive_id,
            emissive,
            translucency,
            selection,
            custom,
            modulation,
        ] = Self::FORMATS.map(|format| Self::image(device, size, format));
        let images = [
            a.map_err(|e| format!("GBuffer A: {e}"))?,
            b.map_err(|e| format!("GBuffer B: {e}"))?,
            c.map_err(|e| format!("GBuffer C: {e}"))?,
            display.map_err(|e| format!("Display conversion: {e}"))?,
            primitive_id.map_err(|e| format!("Deferred primitive index: {e}"))?,
            emissive.map_err(|e| format!("Deferred emission: {e}"))?,
            translucency.map_err(|e| format!("Deferred translucency: {e}"))?,
            selection.map_err(|e| format!("Editor selection depth: {e}"))?,
            custom.map_err(|e| format!("Deferred custom data: {e}"))?,
            modulation.map_err(|e| format!("Deferred modulation: {e}"))?,
        ];
        #[allow(unsafe_code)]
        // SAFETY: All resources and their typed descriptor slots belong to this device.
        let (rtv_stride, srv_stride, selection_dsv, translucent_dsv, custom_dsv) = unsafe {
            let mut slot = dsv.GetCPUDescriptorHandleForHeapStart();
            let dsv_stride =
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_DSV) as usize;
            let depth_view = D3D12_DEPTH_STENCIL_VIEW_DESC {
                Format: DXGI_FORMAT_D32_FLOAT,
                ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            device.CreateDepthStencilView(&depth, Some(&depth_view), slot);
            slot.ptr += dsv_stride;
            device.CreateDepthStencilView(&selection_depth, None, slot);
            let selection = slot;
            slot.ptr += dsv_stride;
            let read_only = D3D12_DEPTH_STENCIL_VIEW_DESC {
                Flags: D3D12_DSV_FLAG_READ_ONLY_DEPTH,
                ..depth_view
            };
            device.CreateDepthStencilView(&depth, Some(&read_only), slot);
            let translucent = slot;
            slot.ptr += dsv_stride;
            let custom_view = D3D12_DEPTH_STENCIL_VIEW_DESC {
                Format: DXGI_FORMAT_D24_UNORM_S8_UINT,
                ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            device.CreateDepthStencilView(&custom_depth, Some(&custom_view), slot);
            (
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize,
                device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
                    as u64,
                selection,
                translucent,
                slot,
            )
        };
        let sky_view = rhi
            .sky_view_pipeline
            .as_ref()
            .map(|_| {
                Self::create_image(
                    device,
                    Self::SKY_VIEW_EXTENT,
                    DXGI_FORMAT_R11G11B10_FLOAT,
                    D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                        | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                )
            })
            .transpose()
            .map_err(|e| format!("Allocate sky view LUT: {e}"))?;
        let result = Self {
            sky_view,
            display_extent,
            tonemap,
            fxaa,
            overlay,
            editor_depth,
            composite,
            view_family,
            family_extent,
            color_grading: Self::create_grading_lut(device)
                .map_err(|e| format!("Initialize grading texture: {e}"))?,
            probe_atlas: radiance_cache::FProbeAtlas::new(rhi)
                .map_err(|e| format!("Create radiance atlas: {e}"))?,
            sky_capture: FSkyLightCapture::new(rhi)
                .map_err(|e| format!("Create scene sky targets: {e}"))?,
            shadow: None,
            surface_cache: None,
            radiosity_hit_distance: None,
            compressed_surface_cache: false,
            light_tables_key: None,
            post_process_textures_key: None,
            ambient_cubemaps_key: None,
            color,
            images,
            depth,
            custom_depth,
            custom_dsv,
            near_clip: 0.,
            selection_dsv,
            translucent_dsv,
            _selection_depth: selection_depth,
            rtv,
            dsv,
            srv,
            rtv_stride,
            srv_stride,
        };
        let table = rhi
            .preintegrated_gf
            .as_ref()
            .ok_or("Missing BRDF system texture")?;
        let mut result = result;
        result.init_views(device, &table.resource, rhi.blue_noise.as_ref());
        result.prepare_light_tables(
            device,
            rhi.ggx_ltc_mat.as_ref(),
            rhi.ggx_ltc_amp.as_ref(),
            rhi.ies_atlas.as_ref().map(|(d, t, s)| (*d, t, *s)),
        );
        result.prepare_post_process_textures(
            device,
            rhi.eye.active_texture(
                rhi.color_grading_lut.as_ref(),
                super::texture::EPostProcessTextureSlot::GradingLut,
            ),
            rhi.eye.active_texture(
                rhi.bloom_dirt_mask.as_ref(),
                super::texture::EPostProcessTextureSlot::BloomDirtMask,
            ),
        );
        result.prepare_ambient_cubemaps(device, [None; 4]);
        result.set_lens_flare_view(device, None);
        result.init_grading_views(device);
        result.init_display_views(device);
        result.init_sky_tables(device);
        Ok(result)
    }

    /// Install or refresh LTC lookup tables and active IES profile array descriptors in the heap.
    pub(super) fn prepare_light_tables(
        &mut self,
        device: &ID3D12Device,
        mat: Option<&FD3D12Texture>,
        amp: Option<&FD3D12Texture>,
        ies: Option<(u64, &FD3D12Texture, u32)>,
    ) {
        let key = (mat.is_some(), amp.is_some(), ies.map(|a| a.0));
        if self.light_tables_key == Some(key) {
            return;
        }
        let srv2d = D3D12_SHADER_RESOURCE_VIEW_DESC {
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
        let ies_array = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2DARRAY,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2DArray: D3D12_TEX2D_ARRAY_SRV {
                    MipLevels: 1,
                    ArraySize: ies.map_or(1, |a| a.2.max(1)),
                    ..Default::default()
                },
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: Slots hold reserved half-float SRVs kept live across GPU submission.
        unsafe {
            let base = self.srv.GetCPUDescriptorHandleForHeapStart();
            let stride = self.srv_stride as usize;
            let slot = |idx: u32| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: base.ptr + idx as usize * stride,
            };
            device.CreateShaderResourceView(
                mat.map(|t| &t.resource),
                Some(&srv2d),
                slot(Self::LTC_MAT_SLOT),
            );
            device.CreateShaderResourceView(
                amp.map(|t| &t.resource),
                Some(&srv2d),
                slot(Self::LTC_AMP_SLOT),
            );
            device.CreateShaderResourceView(
                ies.map(|a| &a.1.resource),
                Some(&ies_array),
                slot(Self::IES_ATLAS_SLOT),
            );
        }
        self.light_tables_key = Some(key);
    }

    /// Install or clear optional 2D grading LUT and bloom dirt mask views when active digests change.
    pub(super) fn prepare_post_process_textures(
        &mut self,
        device: &ID3D12Device,
        lut: Option<(u64, &FD3D12Texture, bool)>,
        dirt: Option<(u64, &FD3D12Texture, bool)>,
    ) {
        let key = [lut.map(|(d, _, s)| (d, s)), dirt.map(|(d, _, s)| (d, s))];
        if self.post_process_textures_key == Some(key) {
            return;
        }
        let srv_for = |srgb: bool| {
            let mut desc = Self::depth_view();
            desc.Format = if srgb {
                DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
            } else {
                DXGI_FORMAT_R8G8B8A8_UNORM
            };
            desc
        };
        #[allow(unsafe_code)]
        // SAFETY: Slots hold reserved RGBA8 SRVs kept live across GPU submission.
        unsafe {
            let base = self.srv.GetCPUDescriptorHandleForHeapStart();
            let stride = self.srv_stride as usize;
            let slot = |idx: u32| D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: base.ptr + idx as usize * stride,
            };
            let lut_desc = srv_for(lut.is_some_and(|x| x.2));
            let dirt_desc = srv_for(dirt.is_some_and(|x| x.2));
            device.CreateShaderResourceView(
                lut.map(|x| &x.1.resource),
                Some(&lut_desc),
                slot(Self::GRADING_LUT_2D_SLOT),
            );
            device.CreateShaderResourceView(
                dirt.map(|x| &x.1.resource),
                Some(&dirt_desc),
                slot(Self::BLOOM_DIRT_MASK_SLOT),
            );
        }
        self.post_process_textures_key = Some(key);
    }

    /// Install or clear up to four HDR ambient cubemap SRVs at t58..t61 when active digests change.
    pub(super) fn prepare_ambient_cubemaps(
        &mut self,
        device: &ID3D12Device,
        cubes: [Option<(u64, &FD3D12Texture)>; 4],
    ) {
        let key = cubes.map(|c| c.map(|(d, _)| d));
        if self.ambient_cubemaps_key == Some(key) {
            return;
        }
        #[allow(unsafe_code)]
        // SAFETY: Reserved slots t58..t61 remain initialized with valid cube SRVs for Tier 1 binding.
        unsafe {
            let base = self.srv.GetCPUDescriptorHandleForHeapStart();
            let stride = self.srv_stride as usize;
            for (index, entry) in cubes.iter().enumerate() {
                let slot = D3D12_CPU_DESCRIPTOR_HANDLE {
                    ptr: base.ptr + (Self::AMBIENT_CUBEMAP_SLOT as usize + index) * stride,
                };
                let mip_levels = entry.map_or(1, |(_, tex)| u32::from(tex.desc().num_mips));
                let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURECUBE,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        TextureCube: D3D12_TEXCUBE_SRV {
                            MipLevels: mip_levels,
                            ..Default::default()
                        },
                    },
                };
                device.CreateShaderResourceView(
                    entry.map(|(_, tex)| &tex.resource),
                    Some(&desc),
                    slot,
                );
            }
        }
        self.ambient_cubemaps_key = Some(key);
    }

    /// Install or clear the composited lens flare texture SRV at t62.
    pub(super) fn set_lens_flare_view(
        &self,
        device: &ID3D12Device,
        texture: Option<&ID3D12Resource>,
    ) {
        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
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
        // SAFETY: Reserved slot t62 holds the frame lens flare output or a typed null view.
        unsafe {
            let mut slot = self.srv.GetCPUDescriptorHandleForHeapStart();
            slot.ptr += Self::LENS_FLARE_SLOT as usize * self.srv_stride as usize;
            device.CreateShaderResourceView(texture, Some(&desc), slot);
        }
    }

    /// Bind the opaque depth SRV for the sample-frequency editor depth prepass.
    pub(super) fn bind_editor_depth(&self, list: &ID3D12GraphicsCommandList) {
        #[allow(unsafe_code)]
        // SAFETY: The read-only depth attachment is installed after the sampled material planes.
        unsafe {
            list.SetDescriptorHeaps(&[Some(self.srv.clone())]);
            let mut view = self.srv.GetGPUDescriptorHandleForHeapStart();
            view.ptr += (4 + Self::SAMPLED.len() as u64) * self.srv_stride;
            list.SetGraphicsRootDescriptorTable(1, view);
        }
    }

    /// Expose reversed-Z samples without changing the depth allocation.
    /// Expose R24 CustomDepth samples without altering the D24S8 resource storage.
    pub(super) fn custom_depth_view() -> D3D12_SHADER_RESOURCE_VIEW_DESC {
        let mut desc = Self::depth_view();
        desc.Format = DXGI_FORMAT_R24_UNORM_X8_TYPELESS;
        desc
    }

    /// Expose G8 CustomStencil samples on plane 1 as unsigned integer green channel.
    pub(super) fn custom_stencil_view() -> D3D12_SHADER_RESOURCE_VIEW_DESC {
        let mut desc = Self::depth_view();
        desc.Format = DXGI_FORMAT_X24_TYPELESS_G8_UINT;
        desc.Anonymous.Texture2D.PlaneSlice = 1;
        desc
    }

    /// Return a single-mip R32F shader resource view for scene depth.
    pub(super) fn depth_view() -> D3D12_SHADER_RESOURCE_VIEW_DESC {
        D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MipLevels: 1,
                    ..Default::default()
                },
            },
        }
    }

    /// Use linear shader views for packed normal, material and display-encoded samples.
    fn init_views(
        &self,
        device: &ID3D12Device,
        gf: &ID3D12Resource,
        noise: Option<&FD3D12Texture>,
    ) {
        let depth_view = Self::depth_view();
        #[allow(unsafe_code)]
        // SAFETY: The device owns the lookup and depth textures for the entire lifetime of this heap.
        unsafe {
            let mut slot = self.srv.GetCPUDescriptorHandleForHeapStart();
            let mut system = slot;
            system.ptr += 17 * self.srv_stride as usize;
            device.CreateShaderResourceView(gf, None, system);
            system.ptr += self.srv_stride as usize;
            let mut noise_view = Self::depth_view();
            noise_view.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
            device.CreateShaderResourceView(noise.map(|t| &t.resource), Some(&noise_view), system);
            slot.ptr += (4 + Self::SAMPLED.len()) * self.srv_stride as usize;
            device.CreateShaderResourceView(&self.depth, Some(&depth_view), slot);
            slot.ptr += self.srv_stride as usize;
            shadow_depth::FShadowDepthAtlas::install(None, device, slot);
            // Keep optional entries initialized on resource binding tier one.
            let (mut ray_slot, stride) = self.ray_views();
            for _ in 0..2 {
                device.CreateShaderResourceView(None, Some(&depth_view), ray_slot);
                ray_slot.ptr += stride;
            }
        }
        for (index, resource) in self.images.iter().enumerate() {
            let format = Self::FORMATS[index];
            let rtv = D3D12_RENDER_TARGET_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_RTV::default(),
                },
            };
            let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: if format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB {
                    DXGI_FORMAT_R8G8B8A8_UNORM
                } else {
                    format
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
            // SAFETY: Each view references an allocated slot with its resource-compatible format.
            unsafe {
                let mut handle = self.srv.GetCPUDescriptorHandleForHeapStart();
                handle.ptr += index * self.srv_stride as usize;
                if index == Self::PRIMITIVE_ID {
                    handle.ptr = self.srv.GetCPUDescriptorHandleForHeapStart().ptr
                        + 16 * self.srv_stride as usize;
                    device.CreateShaderResourceView(resource, Some(&srv), handle);
                }
                if index == Self::CUSTOM_DATA {
                    handle.ptr = self.srv.GetCPUDescriptorHandleForHeapStart().ptr
                        + 12 * self.srv_stride as usize;
                    device.CreateShaderResourceView(resource, Some(&srv), handle);
                }
                if index < 4 {
                    device.CreateShaderResourceView(resource, Some(&srv), handle);
                }
                if let Some(slot) = Self::SAMPLED.iter().position(|&i| i == index) {
                    handle.ptr = self.srv.GetCPUDescriptorHandleForHeapStart().ptr
                        + (4 + slot) * self.srv_stride as usize;
                    let mut linear = srv;
                    linear.Format = format;
                    device.CreateShaderResourceView(resource, Some(&linear), handle);
                }
                if index == 3 {
                    let mut linear = rtv;
                    linear.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
                    device.CreateRenderTargetView(
                        resource,
                        Some(&linear),
                        self.target(Self::FORMATS.len()),
                    );
                    handle.ptr = self.srv.GetCPUDescriptorHandleForHeapStart().ptr
                        + 13 * self.srv_stride as usize;
                    device.CreateShaderResourceView(resource, Some(&srv), handle);
                }
                device.CreateRenderTargetView(resource, Some(&rtv), self.target(index));
            }
        }
    }

    /// Publish the physical atlas after the previous frame has retired.
    pub(super) fn set_surface_cache(
        &mut self,
        device: &ID3D12Device,
        atlas: Option<&FSurfaceCacheAtlas>,
    ) {
        self.surface_cache = atlas.map(|a| a.images.clone());
        self.radiosity_hit_distance = atlas.and_then(|a| a.hit_distance.clone());
        self.compressed_surface_cache = atlas.is_some_and(FSurfaceCacheAtlas::is_compressed);
        #[allow(unsafe_code)]
        // SAFETY: The deferred heap retains the complete atlas set, including null views for empty scenes.
        unsafe {
            let mut slot = self.srv.GetCPUDescriptorHandleForHeapStart();
            slot.ptr += 19 * self.srv_stride as usize;
            for (i, format) in FSurfaceCacheAtlas::formats(self.compressed_surface_cache)
                .into_iter()
                .enumerate()
            {
                let mut desc = Self::depth_view();
                desc.Format = format;
                device.CreateShaderResourceView(
                    self.surface_cache.as_ref().map(|layers| &layers[i]),
                    Some(&desc),
                    slot,
                );
                slot.ptr += self.srv_stride as usize;
            }
            slot.ptr += 5 * self.srv_stride as usize;
            let mut desc = Self::depth_view();
            desc.Format = DXGI_FORMAT_R11G11B10_FLOAT;
            for index in [5, 4] {
                device.CreateShaderResourceView(
                    self.surface_cache.as_ref().map(|a| &a[index]),
                    Some(&desc),
                    slot,
                );
                slot.ptr += self.srv_stride as usize;
            }
            let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: desc.Format,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_UAV::default(),
                },
            };
            for index in [4, 5] {
                device.CreateUnorderedAccessView(
                    self.surface_cache.as_ref().map(|a| &a[index]),
                    None,
                    Some(&uav),
                    slot,
                );
                slot.ptr += self.srv_stride as usize;
            }
            slot.ptr += 6 * self.srv_stride as usize;
            for index in [6, 8, 9, 10, 11, 12] {
                desc.Format = FSurfaceCacheAtlas::RADIOSITY_FORMATS[index - 6];
                device.CreateShaderResourceView(
                    self.surface_cache.as_ref().map(|layers| &layers[index]),
                    Some(&desc),
                    slot,
                );
                slot.ptr += self.srv_stride as usize;
            }
            let mut lighting_view = uav;
            for (offset, format) in FSurfaceCacheAtlas::RADIOSITY_FORMATS
                .into_iter()
                .enumerate()
            {
                lighting_view.Format = format;
                device.CreateUnorderedAccessView(
                    self.surface_cache
                        .as_ref()
                        .map(|layers| &layers[offset + 6]),
                    None,
                    Some(&lighting_view),
                    slot,
                );
                slot.ptr += self.srv_stride as usize;
            }
            FCardRadiosityDispatch::bind(
                device,
                atlas.map(|a| &a.dispatch),
                slot,
                self.srv_stride as usize,
            );
            let mut history = self.srv.GetCPUDescriptorHandleForHeapStart();
            history.ptr += 54 * self.srv_stride as usize;
            let view = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_UINT,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV {
                        NumElements: atlas.map_or(1, |a| a.shadow.vectors * 4),
                        ..Default::default()
                    },
                },
            };
            device.CreateUnorderedAccessView(
                atlas.map(|a| &a.shadow.buffer),
                None,
                Some(&view),
                history,
            );
            let mut hit = self.srv.GetCPUDescriptorHandleForHeapStart();
            hit.ptr += Self::RADIOSITY_HIT_SLOT as usize * self.srv_stride as usize;
            let mut read = Self::depth_view();
            read.Format = DXGI_FORMAT_R16_FLOAT;
            device.CreateShaderResourceView(self.radiosity_hit_distance.as_ref(), Some(&read), hit);
            hit.ptr += self.srv_stride as usize;
            let mut write = uav;
            write.Format = DXGI_FORMAT_R16_FLOAT;
            device.CreateUnorderedAccessView(
                self.radiosity_hit_distance.as_ref(),
                None,
                Some(&write),
                hit,
            );
        }
    }

    /// Bind filtered optical tables after the surface lighting UAV range.
    pub(super) fn set_atmosphere_luts(
        &self,
        device: &ID3D12Device,
        luts: &[Option<texture::FAtmosphereLut>; 2],
    ) {
        let mut desc = Self::depth_view();
        desc.Format = DXGI_FORMAT_R11G11B10_FLOAT;
        #[allow(unsafe_code)]
        // SAFETY: Slots 32 through 37 hold the three atmosphere inputs and matching outputs.
        unsafe {
            let mut slot = self.srv.GetCPUDescriptorHandleForHeapStart();
            slot.ptr += 32 * self.srv_stride as usize;
            for lut in luts {
                let image = lut.as_ref().map(|entry| &entry.image.resource);
                device.CreateShaderResourceView(image, Some(&desc), slot);
                slot.ptr += self.srv_stride as usize;
            }
            device.CreateShaderResourceView(self.sky_view.as_ref(), Some(&desc), slot);
            slot.ptr += self.srv_stride as usize;
            let target = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: desc.Format,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_UAV::default(),
                },
            };
            device.CreateUnorderedAccessView(self.sky_view.as_ref(), None, Some(&target), slot);
            for lut in luts {
                slot.ptr += self.srv_stride as usize;
                let image = lut.as_ref().map(|entry| &entry.image.resource);
                device.CreateUnorderedAccessView(image, None, Some(&target), slot);
            }
        }
    }

    /// Keep LUT pre-exposure independent from the root SRV reused by reflections and fog.
    pub(super) fn set_sky_history(
        &self,
        device: &ID3D12Device,
        history: Option<(&ID3D12Resource, u64)>,
    ) {
        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32G32_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV {
                    FirstElement: history.map_or(0, |(_, index)| index),
                    NumElements: 1,
                    ..Default::default()
                },
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: The history descriptor names a retained pair of floats or a zero-reading null buffer.
        unsafe {
            let mut slot = self.srv.GetCPUDescriptorHandleForHeapStart();
            slot.ptr += 53 * self.srv_stride as usize;
            device.CreateShaderResourceView(history.map(|(buffer, _)| buffer), Some(&desc), slot);
        }
    }

    /// Integrate the local horizon table and make it available to subsequent lighting passes.
    pub(super) fn render_sky_view(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &ID3D12PipelineState,
        capture: bool,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let target = self.sky_view.as_ref().ok_or("Missing sky view target")?;
        let [width, height] = Self::SKY_VIEW_EXTENT;
        let (event, name) = if capture {
            (
                "Scene/SkyAtmosphere/RenderRealTimeSkyCapture",
                "SkyAtmosphere.RealTimeSkyCapViewLut",
            )
        } else {
            (
                "Scene/SkyAtmosphere/RenderSkyViewLut",
                "SkyAtmosphere.SkyViewLut",
            )
        };
        dump.begin(
            event,
            &[
                "SkyAtmosphere.TransmittanceLut",
                "SkyAtmosphere.MultiScatteredLuminanceLut",
            ],
        );
        FD3D12DynamicRHI::transition(
            list,
            target,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        #[allow(unsafe_code)]
        // SAFETY: The scene descriptor table binds the retained view UAV and both optical SRVs.
        unsafe {
            list.SetPipelineState(pipeline);
            list.SetComputeRoot32BitConstant(14, u32::from(capture), 11);
            list.Dispatch(width.div_ceil(8), height.div_ceil(8), 1);
            list.SetComputeRoot32BitConstant(14, 0, 11);
        }
        FD3D12DynamicRHI::transition(
            list,
            target,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        dump.end();
        dump.texture(name, target, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)
            .map_err(|e| format!("Capture sky view table: {e}"))
    }

    /// Restore the sky table to its initial state for the next view.
    pub(super) fn finish_sky_view(&self, list: &ID3D12GraphicsCommandList) {
        if let Some(target) = &self.sky_view {
            FD3D12DynamicRHI::transition(
                list,
                target,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            );
        }
    }

    /// Expose card and mesh rows as structured float4 data and the address maps as byte buffers.
    pub(super) fn set_card_tables(
        &self,
        device: &ID3D12Device,
        scene: &ID3D12Resource,
        ranges: [[usize; 2]; 5],
    ) -> Result<(), String> {
        #[allow(unsafe_code)]
        // SAFETY: Only descriptor metadata is read from the live device buffer.
        let (capacity, mut slot) = unsafe {
            (
                scene.GetDesc().Width,
                self.srv.GetCPUDescriptorHandleForHeapStart(),
            )
        };
        slot.ptr += 23 * self.srv_stride as usize;
        for (i, [row, count]) in ranges.into_iter().enumerate() {
            let raw = i >= 2;
            let stride = if raw { 4u64 } else { 16 };
            let offset = (row as u64)
                .checked_mul(16)
                .ok_or("Card table offset overflow")?;
            let len = u32::try_from(count)
                .map_err(|e| format!("Card table {i} exceeds SRV length: {e}"))?;
            if offset > capacity || u64::from(len) * stride > capacity - offset {
                return Err(format!(
                    "Card table {i} exceeds scene allocation at {offset} with {len} elements"
                ));
            }
            let buffer = D3D12_BUFFER_SRV {
                FirstElement: offset / stride,
                NumElements: len.max(1),
                StructureByteStride: if raw { 0 } else { 16 },
                Flags: if raw {
                    D3D12_BUFFER_SRV_FLAG_RAW
                } else {
                    D3D12_BUFFER_SRV_FLAG_NONE
                },
            };
            let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: if raw {
                    DXGI_FORMAT_R32_TYPELESS
                } else {
                    DXGI_FORMAT_UNKNOWN
                },
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: buffer },
            };
            #[allow(unsafe_code)]
            // SAFETY: Slots 23 through 27 use validated ranges of the retained scene or typed null descriptors.
            unsafe {
                device.CreateShaderResourceView((len != 0).then_some(scene), Some(&desc), slot);
            }
            slot.ptr += self.srv_stride as usize;
        }
        Ok(())
    }

    /// Keep a shadow target across camera updates while its layout remains compatible.
    pub(super) fn prepare_shadow(
        &mut self,
        device: &ID3D12Device,
        extent: [u32; 2],
    ) -> Result<(), String> {
        if self.shadow.as_ref().map_or([0, 0], |s| s.size) == extent {
            return Ok(());
        }
        let next = if extent == [0, 0] {
            None
        } else {
            Some(
                shadow_depth::FShadowDepthAtlas::new(device, extent)
                    .map_err(|e| format!("Prepare shadow texture: {e}"))?,
            )
        };
        #[allow(unsafe_code)]
        // SAFETY: Slot eleven follows the seven deferred inputs and the last submission completed.
        let mut slot = unsafe { self.srv.GetCPUDescriptorHandleForHeapStart() };
        slot.ptr += 11 * self.srv_stride as usize;
        shadow_depth::FShadowDepthAtlas::install(next.as_ref(), device, slot);
        self.shadow = next;
        Ok(())
    }

    /// Offset by the device's actual RTV descriptor size.
    fn target(&self, index: usize) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        #[allow(unsafe_code)]
        // SAFETY: All private callers use a valid attachment index.
        let mut handle = unsafe { self.rtv.GetCPUDescriptorHandleForHeapStart() };
        handle.ptr += index * self.rtv_stride;
        handle
    }

    /// Match the raster viewport and scissor rectangle to the primary GBuffer extent.
    fn bind_viewport(&self, list: &ID3D12GraphicsCommandList) {
        let [w, h] = self.color.sizes;
        #[allow(unsafe_code)]
        // SAFETY: Both descriptors cover the primary GBuffer dimensions retained for the frame.
        unsafe {
            list.RSSetViewports(&[D3D12_VIEWPORT {
                Width: w as f32,
                Height: h as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]);
            list.RSSetScissorRects(&[RECT {
                left: 0,
                top: 0,
                right: w as i32,
                bottom: h as i32,
            }]);
        }
    }

    /// Use reversed-Z for the normal pass and retain its depth for the property passes.
    pub(super) fn bind(&self, list: &ID3D12GraphicsCommandList, index: usize) {
        let rtv = self.target(index);
        let [w, h] = self.color.sizes;
        #[allow(unsafe_code)]
        // SAFETY: Matched extents and sample counts are guaranteed at allocation.
        unsafe {
            let dsv = self.dsv.GetCPUDescriptorHandleForHeapStart();
            if index < 3 {
                list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0., 0, &[]);
            }
            list.OMSetRenderTargets(
                1,
                Some(&rtv),
                false,
                if index < 3 { Some(&dsv) } else { None },
            );
            list.ClearRenderTargetView(rtv, &[0.; 4], None);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                Width: w as f32,
                Height: h as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]);
            list.RSSetScissorRects(&[RECT {
                left: 0,
                top: 0,
                right: w as i32,
                bottom: h as i32,
            }]);
        }
    }

    /// Bind the packed GBuffer, HDR emission and primitive index to the same depth test.
    pub(super) fn bind_deferred(&self, list: &ID3D12GraphicsCommandList) {
        let handles = Self::DEFERRED.map(|i| self.target(i));
        self.bind(list, 1);
        #[allow(unsafe_code)]
        // SAFETY: Six independent RTV handles refer to matching attachments and a shared depth extent.
        unsafe {
            let depth = self.dsv.GetCPUDescriptorHandleForHeapStart();
            list.OMSetRenderTargets(
                handles.len() as u32,
                Some(handles.as_ptr()),
                false,
                Some(&depth),
            );
            for (slot, rtv) in handles.into_iter().enumerate() {
                if slot != 1 {
                    list.ClearRenderTargetView(rtv, &[0.; 4], None);
                }
            }
        }
    }

    /// Switch SceneDepth and PrimitiveId to read-only states for projected decal blending.
    pub(super) fn bind_decals(&self, list: &ID3D12GraphicsCommandList) {
        FD3D12DynamicRHI::transition(
            list,
            &self.depth,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
            Self::TRANSLUCENT_DEPTH,
        );
        FD3D12DynamicRHI::transition(
            list,
            &self.images[Self::PRIMITIVE_ID],
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
        let handles = [5, 0, 1, 2].map(|i| self.target(i));
        self.bind_viewport(list);
        #[allow(unsafe_code)]
        // SAFETY: Four BeforeLighting RTVs and read-only scene depth match the active viewport size.
        unsafe {
            list.OMSetRenderTargets(
                handles.len() as u32,
                Some(handles.as_ptr()),
                false,
                Some(&self.translucent_dsv),
            );
        }
    }

    /// Restore writable SceneDepth and PrimitiveId after projected decals finish.
    pub(super) fn finish_decals(&self, list: &ID3D12GraphicsCommandList) {
        FD3D12DynamicRHI::transition(
            list,
            &self.images[Self::PRIMITIVE_ID],
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        FD3D12DynamicRHI::transition(
            list,
            &self.depth,
            Self::TRANSLUCENT_DEPTH,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
        );
    }

    /// Reuse the diagnostic display attachment while the deferred pass holds read-only depth.
    pub(super) fn bind_editor(&self, list: &ID3D12GraphicsCommandList) {
        let target = self.target(Self::FORMATS.len());
        #[allow(unsafe_code)]
        // SAFETY: The typeless display texture accepts a linear RTV and matches the depth extent.
        unsafe {
            list.OMSetRenderTargets(1, Some(&target), false, Some(&self.translucent_dsv));
            list.ClearRenderTargetView(target, &[0.; 4], None);
        }
    }

    /// Render selected geometry independently of visible opaque depth.
    pub(super) fn bind_selection(&self, list: &ID3D12GraphicsCommandList) {
        let target = self.target(Self::SELECTION);
        #[allow(unsafe_code)]
        // SAFETY: The selection DSV and RTV have identical extents and independent storage.
        unsafe {
            let depth = self.selection_dsv;
            list.OMSetRenderTargets(1, Some(&target), false, Some(&depth));
            list.ClearRenderTargetView(target, &[0.; 4], None);
            list.ClearDepthStencilView(depth, D3D12_CLEAR_FLAG_DEPTH, 0., 0, &[]);
        }
    }

    /// Switch primary scene depth into read-only sampling state for editor primitives.
    pub(super) fn begin_editor_depth(&self, list: &ID3D12GraphicsCommandList) {
        FD3D12DynamicRHI::transition(
            list,
            &self.depth,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
            Self::TRANSLUCENT_DEPTH,
        );
    }

    /// Restore writable primary scene depth after editor primitives.
    pub(super) fn end_editor_depth(&self, list: &ID3D12GraphicsCommandList) {
        FD3D12DynamicRHI::transition(
            list,
            &self.depth,
            Self::TRANSLUCENT_DEPTH,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
        );
    }

    /// Bind and clear CustomDepth/CustomStencil DSV before rendering marked primitives.
    pub(super) fn bind_custom_depth(&self, list: &ID3D12GraphicsCommandList) {
        self.bind_viewport(list);
        #[allow(unsafe_code)]
        // SAFETY: The D24S8 custom depth view belongs to this scene heap and remains live.
        unsafe {
            list.OMSetRenderTargets(0, None, false, Some(&self.custom_dsv));
            list.ClearDepthStencilView(
                self.custom_dsv,
                D3D12_CLEAR_FLAG_DEPTH | D3D12_CLEAR_FLAG_STENCIL,
                0.,
                0,
                &[],
            );
        }
    }

    /// Transition CustomDepth between writable and pixel-shader readable depth/stencil states.
    pub(super) fn finish_custom_depth(&self, list: &ID3D12GraphicsCommandList, read: bool) {
        let (from, to) = if read {
            (D3D12_RESOURCE_STATE_DEPTH_WRITE, Self::TRANSLUCENT_DEPTH)
        } else {
            (Self::TRANSLUCENT_DEPTH, D3D12_RESOURCE_STATE_DEPTH_WRITE)
        };
        FD3D12DynamicRHI::transition(list, &self.custom_depth, from, to);
    }

    /// Preserve opaque depth and accumulate radiance with remaining light transmission in alpha.
    pub(super) fn bind_translucency(&self, list: &ID3D12GraphicsCommandList) {
        let target = self.target(Self::TRANSLUCENCY);
        self.bind_viewport(list);
        FD3D12DynamicRHI::transition(
            list,
            &self.depth,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            Self::TRANSLUCENT_DEPTH,
        );
        #[allow(unsafe_code)]
        // SAFETY: Both views share the BasePass extent and remain alive through command execution.
        unsafe {
            list.OMSetRenderTargets(1, Some(&target), false, Some(&self.translucent_dsv));
            list.ClearRenderTargetView(target, &[0., 0., 0., 1.], None);
        }
    }

    const TRANSLUCENT_DEPTH: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATES(
        D3D12_RESOURCE_STATE_DEPTH_READ.0 | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0,
    );

    /// Accumulate colored background transmission independently from translucent radiance.
    pub(super) fn bind_modulation(&self, list: &ID3D12GraphicsCommandList) {
        let target = self.target(Self::MODULATION);
        #[allow(unsafe_code)]
        // SAFETY: The color view shares the active read-only depth extent and frame lifetime.
        unsafe {
            list.OMSetRenderTargets(1, Some(&target), false, Some(&self.translucent_dsv));
            list.ClearRenderTargetView(target, &[1.; 4], None);
        }
    }

    /// Restore the depth state expected by deferred resolve and the next frame.
    pub(super) fn finish_translucency(&self, list: &ID3D12GraphicsCommandList) {
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        FD3D12DynamicRHI::transition(list, &self.depth, Self::TRANSLUCENT_DEPTH, read);
        for index in [Self::TRANSLUCENCY, Self::MODULATION] {
            FD3D12DynamicRHI::transition(
                list,
                &self.images[index],
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                read,
            );
        }
    }

    /// Make the attachments shader-readable for one deferred dispatch and restore them afterwards.
    pub(super) fn transition_deferred(&self, list: &ID3D12GraphicsCommandList, read: bool) {
        let mut before = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let mut after = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        if !read {
            std::mem::swap(&mut before, &mut after);
        }
        let (from, to) = if read {
            (D3D12_RESOURCE_STATE_DEPTH_WRITE, after)
        } else {
            (before, D3D12_RESOURCE_STATE_DEPTH_WRITE)
        };
        if let Some(shadow) = &self.shadow {
            shadow.transition(list, read)
        }
        if let Some(hit) = &self.radiosity_hit_distance {
            FD3D12DynamicRHI::transition(list, hit, before, after);
        }
        if let Some(layers) = &self.surface_cache {
            for (index, layer) in layers.iter().enumerate() {
                if self.compressed_surface_cache && (1..=3).contains(&index) {
                    continue;
                }
                FD3D12DynamicRHI::transition(list, layer, before, after);
            }
        }
        FD3D12DynamicRHI::transition(list, &self.depth, from, to);
        if read {
            for index in Self::DEFERRED.into_iter().chain([Self::SELECTION, 3]) {
                FD3D12DynamicRHI::transition(list, &self.images[index], before, after);
            }
        } else {
            self.finish_custom_depth(list, false);
            for index in Self::DEFERRED.into_iter().chain([
                Self::TRANSLUCENCY,
                Self::MODULATION,
                Self::SELECTION,
                3,
            ]) {
                FD3D12DynamicRHI::transition(list, &self.images[index], before, after);
            }
        }
    }

    /// Reserve adjacent descriptors for the TLAS and original material addresses.
    pub(super) fn ray_views(&self) -> (D3D12_CPU_DESCRIPTOR_HANDLE, usize) {
        #[allow(unsafe_code)]
        // SAFETY: Slots fourteen and fifteen are reserved for DXR in the deferred descriptor table.
        let mut slot = unsafe { self.srv.GetCPUDescriptorHandleForHeapStart() };
        slot.ptr += 14 * self.srv_stride as usize;
        (slot, self.srv_stride as usize)
    }

    /// Rebind retained shader views after switching compute signatures.
    pub(super) fn sample_deferred(&self, list: &ID3D12GraphicsCommandList) {
        #[allow(unsafe_code)]
        // SAFETY: Slots four through ten hold the retained MRT shader views for root table seven.
        unsafe {
            let mut handle = self.srv.GetGPUDescriptorHandleForHeapStart();
            list.SetDescriptorHeaps(&[Some(self.srv.clone())]);
            self.bind_sky_table(list, FSkyLightCapture::SAMPLE_TABLE);
            handle.ptr += 11 * self.srv_stride;
            list.SetComputeRootDescriptorTable(13, handle);
            list.SetComputeRoot32BitConstant(10, self.near_clip.to_bits(), 0);
        }
    }

    /// Sample one completed attachment and restore it for the next geometry pass.
    pub(super) fn sample(
        &self,
        list: &ID3D12GraphicsCommandList,
        index: usize,
        quad: &simple::FSimpleElementBuffers,
    ) {
        let image = &self.images[index];
        FD3D12DynamicRHI::transition(
            list,
            image,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
        #[allow(unsafe_code)]
        // SAFETY: The selected SRV is in the bound heap and remains immutable through submission.
        unsafe {
            let mut handle = self.srv.GetGPUDescriptorHandleForHeapStart();
            handle.ptr += self.srv_stride * index as u64;
            list.SetDescriptorHeaps(&[Some(self.srv.clone())]);
            list.SetGraphicsRootDescriptorTable(1, handle);
        }
        quad.draw(list);
        FD3D12DynamicRHI::transition(
            list,
            image,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
    }
}

pub(super) struct FCardCaptureAtlas {
    pub(super) requested: rhi::ESurfaceCacheCompression,
    pub(super) compression: rhi::ESurfaceCacheCompression,
    blocks: Option<ID3D12Resource>,
    lighting: FCardCaptureLightingAtlas,
    pub(super) size: [u32; 2],
    pub(super) images: [ID3D12Resource; 3],
    pub(super) depth: shadow_depth::FShadowDepthAtlas,
    rtv: ID3D12DescriptorHeap,
    stride: usize,
}

impl FCardCaptureAtlas {
    pub(super) const FORMATS: [DXGI_FORMAT; 3] = [
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R11G11B10_FLOAT,
    ];

    /// Create a compact capture atlas with separate albedo, normal and radiance targets.
    pub(super) fn new(
        device: &ID3D12Device,
        size: [u32; 2],
        requested: rhi::ESurfaceCacheCompression,
    ) -> Result<Self, String> {
        if size.iter().any(|&n| n == 0 || n > 16384) {
            return Err(format!("Invalid capture atlas {size:?}"));
        }
        let depth = shadow_depth::FShadowDepthAtlas::new(device, size)
            .map_err(|e| format!("Create card depth: {e}"))?;
        let [a, n, e] = Self::FORMATS.map(|format| FSceneTextures::image(device, size, format));
        let images = [
            a.map_err(|e| format!("Create card albedo: {e}"))?,
            n.map_err(|e| format!("Create card normal: {e}"))?,
            e.map_err(|e| format!("Create card emissive: {e}"))?,
        ];
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            NumDescriptors: images.len() as u32,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
            NodeMask: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The descriptor count equals the number of textures and each format supports an RTV.
        let (rtv, stride) = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Create card descriptors: {e}"))?;
            let stride = device.GetDescriptorHandleIncrementSize(desc.Type) as usize;
            let mut handle = heap.GetCPUDescriptorHandleForHeapStart();
            for image in &images {
                device.CreateRenderTargetView(image, None, handle);
                handle.ptr += stride;
            }
            (heap, stride)
        };
        let compression = FD3D12AdapterDesc::surface_cache_compression(device, requested)
            .map_err(|e| format!("Select Lumen atlas compression: {e}"))?;
        tracing::debug!(
            ?requested,
            ?compression,
            ?size,
            "Created card capture atlas"
        );
        Ok(Self {
            requested,
            compression,
            blocks: if compression == rhi::ESurfaceCacheCompression::CopyTextureRegion {
                Some(
                    FD3D12DynamicRHI::surface_texture(
                        device,
                        size.map(|n| n.div_ceil(4)),
                        DXGI_FORMAT_R32G32B32A32_UINT,
                        true,
                    )
                    .map_err(|e| format!("Create compressed capture blocks: {e}"))?,
                )
            } else {
                None
            },
            lighting: FCardCaptureLightingAtlas::new(device, size)
                .map_err(|e| format!("Prepare temporary card lighting: {e}"))?,
            size,
            images,
            depth,
            rtv,
            stride,
        })
    }

    /// Clear the transient surfaces once before emitting any page rectangles.
    pub(super) fn begin(&self, list: &ID3D12GraphicsCommandList) {
        let depth = self.depth.depth_handle();
        #[allow(unsafe_code)]
        // SAFETY: The atlas retains three contiguous render targets and a matching writable DSV.
        unsafe {
            let mut handle = self.rtv.GetCPUDescriptorHandleForHeapStart();
            list.OMSetRenderTargets(3, Some(&handle), true, Some(&depth));
            list.ClearDepthStencilView(depth, D3D12_CLEAR_FLAG_DEPTH, 0., 0, &[]);
            for clear in [[0.; 4], [0.5, 0.5, 0., 0.], [0.; 4]] {
                list.ClearRenderTargetView(handle, &clear, None);
                handle.ptr += self.stride;
            }
        }
    }

    /// Restrict card rasterization to a half-open rectangle, including nonsquare suballocations.
    pub(super) fn viewport(
        &self,
        list: &ID3D12GraphicsCommandList,
        rect: [[u32; 2]; 2],
    ) -> Result<(), String> {
        let [[x, y], [end_x, end_y]] = rect;
        if x >= end_x || y >= end_y || end_x > self.size[0] || end_y > self.size[1] {
            return Err(format!(
                "Invalid capture region {rect:?} for {:?}",
                self.size
            ));
        }
        let viewport = D3D12_VIEWPORT {
            TopLeftX: x as f32,
            TopLeftY: y as f32,
            Width: (end_x - x) as f32,
            Height: (end_y - y) as f32,
            MinDepth: 0.,
            MaxDepth: 1.,
        };
        let scissor = RECT {
            left: x as i32,
            top: y as i32,
            right: end_x as i32,
            bottom: end_y as i32,
        };
        #[allow(unsafe_code)]
        // SAFETY: The validated pixel bounds lie within the dimensions of every bound target.
        unsafe {
            list.RSSetViewports(&[viewport]);
            list.RSSetScissorRects(&[scissor]);
        }
        Ok(())
    }

    /// Capture native page outputs before reusing the temporary atlas.
    pub(super) fn dump(&self, dump: &mut dump_gpu::FDump) -> Result<(), String> {
        for (name, image) in [
            "Lumen.CardCaptureAlbedoAtlas",
            "Lumen.CardCaptureNormalAtlas",
            "Lumen.CardCaptureEmissiveAtlas",
        ]
        .into_iter()
        .zip(&self.images)
        {
            dump.texture(name, image, D3D12_RESOURCE_STATE_RENDER_TARGET)
                .map_err(|e| format!("Read {name}: {e}"))?;
        }
        dump.texture(
            "Lumen.CardCaptureDepthStencilAtlas",
            &self.depth.resource,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
        )
        .map_err(|e| format!("Read Lumen card capture depth: {e}"))
    }
}

/// Keep visibility explicit because the rectangle VS and lighting PS both use register zero.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ECardCopyStage {
    Compress,
    Material,
    Reproject,
    Resample,
    Publish,
}

impl ECardCopyStage {
    /// Describe exactly the SRVs used by the active entry point.
    fn resource_count(self) -> u32 {
        match self {
            Self::Compress => 3,
            Self::Material => 4,
            Self::Reproject => 7,
            Self::Resample => 9,
            Self::Publish => 6,
        }
    }

    /// Reserve pixel UAV registers after the three simultaneous color attachments.
    fn outputs(self) -> D3D12_DESCRIPTOR_RANGE {
        D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
            BaseShaderRegister: if self == Self::Publish { 3 } else { 0 },
            NumDescriptors: match self {
                Self::Publish => 2,
                Self::Compress => 1,
                _ => 4,
            },
            ..Default::default()
        }
    }

    /// Use a clamped bilinear sampler only for projections into the old physical pages.
    fn sampler(self) -> D3D12_STATIC_SAMPLER_DESC {
        let compute = self == Self::Resample;
        D3D12_STATIC_SAMPLER_DESC {
            Filter: if compute {
                D3D12_FILTER_MIN_MAG_LINEAR_MIP_POINT
            } else {
                D3D12_FILTER_MIN_MAG_MIP_POINT
            },
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D12_COMPARISON_FUNC_ALWAYS,
            MaxLOD: f32::MAX,
            ShaderVisibility: if compute {
                D3D12_SHADER_VISIBILITY_ALL
            } else {
                D3D12_SHADER_VISIBILITY_PIXEL
            },
            ..Default::default()
        }
    }
}

struct FCardBlockEncoder<'a> {
    list: &'a ID3D12GraphicsCommandList,
    direct: bool,
    source_size: [u32; 2],
    bindings: &'a FCardCopyBindings,
    pipeline: &'a FCardCompressionPipeline,
    size: [u32; 2],
}

impl FCardBlockEncoder<'_> {
    /// Address a separate alias per layer or the shared temporary block UAV.
    fn output(&self, index: usize) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        let slot = if self.direct { index as u32 } else { 0 };
        self.bindings
            .table(FCardHistoryDescriptors::BLOCK_OUTPUT + slot)
    }

    /// Encode zero-valued texels with the layer codec to obtain its valid empty block.
    fn clear(&self, index: usize) {
        let [w, h] = self.size;
        let [w, h] = if self.direct { [w * 4, h * 4] } else { [w, h] };
        let constants = [0, 0, 0, 0, w, h];
        let output = self.output(index);
        let list = self.list;
        #[allow(unsafe_code)]
        // SAFETY: The clear signature binds one uint4 UAV followed by a padded float3 and uint2.
        unsafe {
            list.SetDescriptorHeaps(&[Some(self.bindings.heap.clone())]);
            list.SetComputeRootSignature(&self.pipeline.clear_root);
            list.SetPipelineState(&self.pipeline.clear[index]);
            list.SetComputeRootDescriptorTable(0, output);
            list.SetComputeRoot32BitConstants(1, 6, constants.as_ptr().cast(), 0);
            list.Dispatch(w.div_ceil(8), h.div_ceil(8), 1);
        }
    }

    /// Rasterize one fragment per complete block using the capture rectangle stream.
    fn draw(&self, index: usize) {
        let [w, h] = self.size;
        let u = 1. / w as f32;
        let v = 1. / h as f32;
        let [s, t] = self.source_size.map(|n| 1. / n as f32);
        let vertex = [0.25, u, v, 0., s, t, 0.];
        let pixel = [s * 0.25, t * 0.25];
        let list = self.list;
        let rects = self.bindings.table(if self.direct {
            0
        } else {
            FCardHistoryDescriptors::CAPTURE_RECTS
        });
        let textures = self.bindings.table(2);
        let output = self.output(index);
        #[allow(unsafe_code)]
        // SAFETY: The captured texture SRVs and disjoint output blocks outlive command execution.
        unsafe {
            list.OMSetRenderTargets(0, None, false, None);
            list.SetDescriptorHeaps(&[Some(self.bindings.heap.clone())]);
            list.SetGraphicsRootSignature(&self.pipeline.root);
            list.SetPipelineState(&self.pipeline.encode[index]);
            list.SetGraphicsRootDescriptorTable(0, rects);
            list.SetGraphicsRootDescriptorTable(1, textures);
            list.SetGraphicsRoot32BitConstants(2, 7, vertex.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(3, 2, pixel.as_ptr().cast(), 0);
            list.SetGraphicsRootDescriptorTable(4, output);
            FCardCopyPipeline::set_viewport(list, [w, h]);
            list.DrawInstanced(6, self.bindings.count, 0, 0);
        }
    }

    /// Synchronize each staging write with the region copies and restore both resources.
    fn transfer(
        &self,
        blocks: &ID3D12Resource,
        destination: &ID3D12Resource,
        regions: &[texture_copy::FBlockCopyRegion],
    ) {
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let read = D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE;
        let src = D3D12_RESOURCE_STATE_COPY_SOURCE;
        let dst = D3D12_RESOURCE_STATE_COPY_DEST;
        FD3D12DynamicRHI::transition(self.list, blocks, write, src);
        FD3D12DynamicRHI::transition(self.list, destination, read, dst);
        FD3D12DynamicRHI::copy_texture_blocks(self.list, blocks, destination, regions);
        FD3D12DynamicRHI::transition(self.list, destination, dst, read);
        FD3D12DynamicRHI::transition(self.list, blocks, src, write);
    }
}

struct FCardCompressionPipeline {
    root: ID3D12RootSignature,
    encode: [ID3D12PipelineState; 3],
    clear_root: ID3D12RootSignature,
    clear: [ID3D12PipelineState; 3],
    staging: texture_copy::FTextureCopy,
}

impl FCardCompressionPipeline {
    /// Compile the native block encoders with a single uint4 UAV and no color attachments.
    fn new(
        device: &ID3D12Device,
        shaders: &render_core::shader::FCardCaptureShaders,
    ) -> Result<Self, String> {
        let root = FCardCopyPipeline::signature(device, ECardCopyStage::Compress)
            .map_err(|e| format!("Create capture compression signature: {e}"))?;
        let encode = |index: usize| {
            FD3D12DynamicRHI::graphics_pipeline(
                device,
                &root,
                &shaders.rectangles,
                &shaders.compress[index],
                |desc| {
                    desc.NumRenderTargets = 0;
                    desc.RTVFormats[0] = DXGI_FORMAT_UNKNOWN;
                },
            )
            .map_err(|e| format!("Create encoder for material layer {index}: {e}"))
        };
        let encode = [encode(0)?, encode(1)?, encode(2)?];
        let output = ECardCopyStage::Compress.outputs();
        let all = D3D12_SHADER_VISIBILITY_ALL;
        let clear_root = uav::compute_root(
            device,
            &[
                FCardCopyPipeline::table(all, &output),
                FCardCopyPipeline::constants(all, 6),
            ],
        )
        .map_err(|e| format!("Create compressed clear signature: {e}"))?;
        let clear = |index: usize| {
            uav::compute_pso(device, &clear_root, &shaders.clear_compressed[index])
                .map_err(|e| format!("Create block clear for layer {index}: {e}"))
        };
        let clear = [clear(0)?, clear(1)?, clear(2)?];
        let staging = texture_copy::FTextureCopy::new(device, &shaders.dump_texture)
            .map_err(|e| format!("Prepare material atlas readback: {e}"))?;
        Ok(Self {
            root,
            encode,
            clear_root,
            clear,
            staging,
        })
    }
}

pub(super) struct FCardCopyPipeline {
    compression: FCardCompressionPipeline,
    root: ID3D12RootSignature,
    layers: [ID3D12PipelineState; 4],
    material_root: ID3D12RootSignature,
    material_resample: ID3D12PipelineState,
    resample_root: ID3D12RootSignature,
    resample: ID3D12PipelineState,
    publish_root: ID3D12RootSignature,
    publish: ID3D12PipelineState,
}

impl FCardCopyPipeline {
    /// Match both the scissor and viewport to the destination's texel or block grid.
    fn set_viewport(list: &ID3D12GraphicsCommandList, [w, h]: [u32; 2]) {
        #[allow(unsafe_code)]
        // SAFETY: The allocated destination bounds fit in signed scissor coordinates.
        unsafe {
            list.RSSetViewports(&[D3D12_VIEWPORT {
                Width: w as f32,
                Height: h as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]);
            list.RSSetScissorRects(&[RECT {
                left: 0,
                top: 0,
                right: w as i32,
                bottom: h as i32,
            }]);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        }
    }

    /// Expose one contiguous register range from a descriptor table.
    fn table(
        visibility: D3D12_SHADER_VISIBILITY,
        range: &D3D12_DESCRIPTOR_RANGE,
    ) -> D3D12_ROOT_PARAMETER {
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            ShaderVisibility: visibility,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: range,
                },
            },
        }
    }

    /// Bind the exact number of constant words consumed by one stage.
    fn constants(visibility: D3D12_SHADER_VISIBILITY, count: u32) -> D3D12_ROOT_PARAMETER {
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            ShaderVisibility: visibility,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    Num32BitValues: count,
                    ..Default::default()
                },
            },
        }
    }

    /// Serialize stage-specific registers while their descriptor ranges are alive.
    fn signature(
        device: &ID3D12Device,
        stage: ECardCopyStage,
    ) -> Result<ID3D12RootSignature, String> {
        let srv = |count| D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: count,
            ..Default::default()
        };
        let rectangles = srv(2);
        let resources = srv(stage.resource_count());
        let outputs = stage.outputs();
        let vertex = D3D12_SHADER_VISIBILITY_VERTEX;
        let pixel = D3D12_SHADER_VISIBILITY_PIXEL;
        let all = D3D12_SHADER_VISIBILITY_ALL;
        let params = match stage {
            ECardCopyStage::Resample => vec![
                Self::table(all, &resources),
                Self::table(all, &outputs),
                Self::constants(all, 5),
            ],
            ECardCopyStage::Compress
            | ECardCopyStage::Material
            | ECardCopyStage::Publish
            | ECardCopyStage::Reproject => {
                let mut params = vec![
                    Self::table(vertex, &rectangles),
                    Self::table(pixel, &resources),
                    Self::constants(vertex, 7),
                ];
                if stage == ECardCopyStage::Compress {
                    params.push(Self::constants(pixel, 2));
                    params.push(Self::table(pixel, &outputs));
                }
                if stage == ECardCopyStage::Reproject {
                    params.push(Self::constants(pixel, 5));
                }
                if stage == ECardCopyStage::Publish {
                    params.push(Self::constants(pixel, 4));
                    params.push(Self::table(pixel, &outputs));
                }
                params
            }
        };
        let sampler = stage.sampler();
        let signature = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let mut serialized = None;
        #[allow(unsafe_code)]
        // SAFETY: Parameter ranges and the sampler outlive serialization and retain stage-specific visibility.
        unsafe {
            D3D12SerializeRootSignature(
                &signature,
                D3D_ROOT_SIGNATURE_VERSION_1,
                &mut serialized,
                None,
            )
        }
        .map_err(|e| format!("Serialize surface copy signature: {e}"))?;
        let blob = serialized.ok_or("Missing surface copy signature")?;
        #[allow(unsafe_code)]
        // SAFETY: The blob owns the entire byte slice until root creation returns.
        unsafe {
            device.CreateRootSignature(
                0,
                std::slice::from_raw_parts(
                    blob.GetBufferPointer().cast::<u8>(),
                    blob.GetBufferSize(),
                ),
            )
        }
        .map_err(|e| format!("Create surface copy signature: {e}"))
    }
    /// Build the three-target pass that restores lighting and reconstructs final radiance.
    fn lighting_pipeline(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        vertex: &[u8],
        pixel: &[u8],
    ) -> Result<ID3D12PipelineState, String> {
        FD3D12DynamicRHI::graphics_pipeline(device, root, vertex, pixel, |desc| {
            desc.NumRenderTargets = 3;
            desc.RTVFormats[..3].fill(DXGI_FORMAT_R11G11B10_FLOAT);
        })
        .map_err(|e| format!("Create lighting history publication PSO: {e}"))
    }

    /// Compile capture operations in the same order as the global shader map.
    pub(super) fn new(
        device: &ID3D12Device,
        shaders: &render_core::shader::FCardCaptureShaders,
    ) -> Result<Self, String> {
        let root = Self::signature(device, ECardCopyStage::Material)
            .map_err(|e| format!("Bind material copy: {e}"))?;
        let create = |layer: usize| {
            FD3D12DynamicRHI::graphics_pipeline(
                device,
                &root,
                &shaders.rectangles,
                &shaders.materials[layer],
                |desc| {
                    desc.RTVFormats[0] = FSurfaceCacheAtlas::FORMATS[layer];
                },
            )
            .map_err(|e| format!("Create surface layer {layer}: {e}"))
        };
        let layers = [create(0)?, create(1)?, create(2)?, create(3)?];
        let material_root = Self::signature(device, ECardCopyStage::Reproject)
            .map_err(|e| format!("Bind material reprojection: {e}"))?;
        let material_resample = FD3D12DynamicRHI::graphics_pipeline(
            device,
            &material_root,
            &shaders.rectangles,
            &shaders.material_resample,
            |desc| {
                desc.NumRenderTargets = 3;
                desc.RTVFormats[..3].copy_from_slice(&FCardCaptureAtlas::FORMATS);
                desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
                desc.DepthStencilState.DepthEnable = TRUE;
                desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
                desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_ALWAYS;
            },
        )
        .map_err(|e| format!("Create material reprojection PSO: {e}"))?;
        let resample_root = Self::signature(device, ECardCopyStage::Resample)
            .map_err(|e| format!("Bind history resampling: {e}"))?;
        let publish_root = Self::signature(device, ECardCopyStage::Publish)
            .map_err(|e| format!("Bind history publication: {e}"))?;
        let kernel = shaders.history_kernel(FD3D12AdapterDesc::wave_lane_range(device));
        let resample = uav::compute_pso(device, &resample_root, kernel)
            .map_err(|e| format!("Create history resampling PSO: {e}"))?;
        let publish =
            Self::lighting_pipeline(device, &publish_root, &shaders.rectangles, &shaders.publish)
                .map_err(|e| format!("Compile history publication: {e}"))?;
        Ok(Self {
            root,
            layers,
            compression: FCardCompressionPipeline::new(device, shaders)
                .map_err(|e| format!("Build surface compression passes: {e}"))?,
            material_root,
            material_resample,
            resample_root,
            resample,
            publish_root,
            publish,
        })
    }
}

#[repr(C, align(16))]
#[derive(
    Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters,
)]
pub(super) struct FRadiosityTexelTraceParameters {
    pub page_data: u32,
    pub update_data: u32,
    pub card_tiles: u32,
    pub probe_occlusion: u32,
    pub physical_size: u32,
    pub sampling: u32,
    pub max_trace_distance: f32,
    pub diffuse_color_boost: f32,
}

impl FRadiosityTexelTraceParameters {
    /// Decode the page tile count from the word shared with the shader dispatch guard.
    fn tile_count(self) -> u32 {
        self.sampling >> 7
    }

    /// Publish the two packed constant registers to all seven radiosity permutations.
    fn bind(&self, list: &ID3D12GraphicsCommandList) {
        use render_core::FShaderParameterStruct;
        let bytes = self.parameter_bytes();
        #[allow(unsafe_code)]
        // SAFETY: The Pod layout fills the eight DWORDs reserved by root parameter four.
        unsafe {
            list.SetComputeRoot32BitConstants(4, 8, bytes.as_ptr().cast(), 0);
        }
    }
}

struct FCardRadiosityDispatch {
    tiles: ID3D12Resource,
    arguments: ID3D12Resource,
    signature: ID3D12CommandSignature,
    layout: rhi::FRHIRadiosityLayout,
}

impl FCardRadiosityDispatch {
    const ARGUMENT_WORDS: u32 = 15;

    /// Allocate one entry per possible sub-tile and reserve a separate counter word.
    fn new(device: &ID3D12Device, layout: rhi::FRHIRadiosityLayout) -> Result<Self, String> {
        let capacity = layout.tile_capacity;
        let allocate = |words: u32| {
            FD3D12DynamicRHI::commit_buffer(
                device,
                words as usize * 4,
                D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )
            .map_err(|e| format!("Allocate {words} radiosity words: {e}"))
        };
        Ok(Self {
            tiles: allocate(1 + capacity).map_err(|e| format!("Allocate tile queue: {e}"))?,
            arguments: allocate(Self::ARGUMENT_WORDS)
                .map_err(|e| format!("Allocate dispatch records: {e}"))?,
            signature: FD3D12DynamicRHI::dispatch_signature(device)
                .map_err(|e| format!("Initialize indirect dispatch: {e}"))?,
            layout,
        })
    }

    /// Publish typed views for the compacted queue and dispatch records.
    fn bind(
        device: &ID3D12Device,
        dispatch: Option<&Self>,
        mut slot: D3D12_CPU_DESCRIPTOR_HANDLE,
        stride: usize,
    ) {
        for (resource, words) in [
            (
                dispatch.map(|work| &work.tiles),
                dispatch.map_or(1, |work| 1 + work.layout.tile_capacity),
            ),
            (dispatch.map(|work| &work.arguments), Self::ARGUMENT_WORDS),
        ] {
            let view = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_UINT,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV {
                        NumElements: words,
                        ..Default::default()
                    },
                },
            };
            #[allow(unsafe_code)]
            // SAFETY: The final two slots have matching typed buffer descriptors even in an empty scene.
            unsafe {
                device.CreateUnorderedAccessView(resource, None, Some(&view), slot);
            }
            slot.ptr += stride;
        }
    }

    /// Execute the allocator, compaction or argument shader on the bound queue.
    fn dispatch_direct(
        list: &ID3D12GraphicsCommandList,
        pipeline: &ID3D12PipelineState,
        groups: u32,
    ) {
        #[allow(unsafe_code)]
        // SAFETY: The validated page count bounds each group and the PSO uses the active compute root.
        unsafe {
            list.SetPipelineState(pipeline);
            list.Dispatch(groups, 1, 1);
        }
    }

    /// Copy the compacted prefix capacity and generated dispatch records only on captured frames.
    fn capture_work(
        &self,
        dump: &mut dump_gpu::FDump,
        stage: rhi::ERHIRadiosityPass,
        work: u32,
    ) -> Result<(), String> {
        use rhi::{ERHIRadiosityBinding as B, ERHIRadiosityPass as P};
        if !dump.active() {
            return Ok(());
        }
        match stage {
            P::Build => dump
                .buffer(
                    B::TileQueue.name(),
                    &self.tiles,
                    "PF_R32_UINT",
                    [work + 1, 1],
                )
                .map_err(|e| format!("Read compacted probes: {e}")),
            P::Arguments => dump
                .buffer(B::Arguments.name(), &self.arguments, "PF_R32_UINT", [3, 5])
                .map_err(|e| format!("Read dispatch arguments: {e}")),
            _ => Ok(()),
        }
    }

    /// Execute the selected record without waiting for CPU visibility of the tile count.
    fn execute(&self, list: &ID3D12GraphicsCommandList, pipeline: &ID3D12PipelineState, slot: u64) {
        let offset = slot * std::mem::size_of::<D3D12_DISPATCH_ARGUMENTS>() as u64;
        #[allow(unsafe_code)]
        // SAFETY: Each slot addresses one dispatch triple in the indirect argument buffer.
        unsafe {
            list.SetPipelineState(pipeline);
            list.ExecuteIndirect(&self.signature, 1, &self.arguments, offset, None, 0);
        }
    }
}

/// Byte ranges in the per-capture upload, including padding for empty source tables.
#[derive(Clone, Copy)]
struct FCardHistoryRange {
    offset: u64,
    bytes: u32,
}

impl FCardHistoryRange {
    /// Validate typed element boundaries before creating an SRV.
    fn view(
        self,
        format: DXGI_FORMAT,
        element: u32,
    ) -> Result<D3D12_SHADER_RESOURCE_VIEW_DESC, String> {
        if self.bytes == 0
            || !self.bytes.is_multiple_of(element)
            || !self.offset.is_multiple_of(u64::from(element))
        {
            return Err(format!(
                "Invalid history buffer interval {}+{} for stride {element}",
                self.offset, self.bytes
            ));
        }
        let buffer = D3D12_BUFFER_SRV {
            FirstElement: self.offset / u64::from(element),
            NumElements: self.bytes / element,
            StructureByteStride: if format == DXGI_FORMAT_UNKNOWN {
                element
            } else {
                0
            },
            Flags: if format == DXGI_FORMAT_R32_TYPELESS {
                D3D12_BUFFER_SRV_FLAG_RAW
            } else {
                D3D12_BUFFER_SRV_FLAG_NONE
            },
        };
        Ok(D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: buffer },
        })
    }
}

/// One immutable upload shared by the old card scene and both destination work lists.
struct FCardHistoryUpload {
    buffer: ID3D12Resource,
    cards: FCardHistoryRange,
    table: FCardHistoryRange,
    pages: FCardHistoryRange,
    tiles: FCardHistoryRange,
}

impl FCardHistoryUpload {
    /// Reserve an aligned view without copying payloads into a second staging vector.
    fn reserve(cursor: &mut usize, data: &[u8]) -> Result<FCardHistoryRange, String> {
        let offset = cursor
            .checked_next_multiple_of(16)
            .ok_or("History alignment overflow")?;
        *cursor = offset
            .checked_add(data.len())
            .ok_or("History upload size overflow")?;
        let bytes = u32::try_from(data.len()).map_err(|e| format!("Measure history range: {e}"))?;
        Ok(FCardHistoryRange {
            offset: offset as u64,
            bytes,
        })
    }

    /// Supply one addressable row when the reset permutation has no previous page scene.
    fn lookup(data: &[u8]) -> &[u8] {
        if data.is_empty() { &[0; 16] } else { data }
    }

    /// Upload the old lookups and packed requests together to avoid per-page mappings.
    fn new(
        rhi: &FD3D12DynamicRHI,
        source: &rhi::FRHICardCapture,
        clear: bool,
    ) -> Result<Self, String> {
        let (page_bytes, tile_bytes) = source
            .resample_work_lists(clear)
            .map_err(|e| format!("Pack resample dispatch: {e}"))?;
        let rectangles = FCardCopyBindings::rectangles(source)
            .map_err(|e| format!("Prepare copy rectangles: {e}"))?;
        let card_data = Self::lookup(&source.previous_cards);
        let page_table = Self::lookup(&source.previous_page_table);
        let mut size = rectangles.len();
        let cards = Self::reserve(&mut size, card_data)
            .map_err(|e| format!("Reserve previous cards: {e}"))?;
        let table = Self::reserve(&mut size, page_table)
            .map_err(|e| format!("Reserve previous table: {e}"))?;
        let pages = Self::reserve(&mut size, &page_bytes)
            .map_err(|e| format!("Reserve page requests: {e}"))?;
        let tiles = Self::reserve(&mut size, &tile_bytes)
            .map_err(|e| format!("Reserve tile requests: {e}"))?;
        let buffer = rhi
            .buffer(size, D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate unified card capture upload: {e}"))?;
        FD3D12DynamicRHI::upload_regions(
            &buffer,
            &[
                (0, &rectangles),
                (cards.offset as usize, card_data),
                (table.offset as usize, page_table),
                (pages.offset as usize, &page_bytes),
                (tiles.offset as usize, &tile_bytes),
            ],
        )
        .map_err(|e| format!("Upload card history requests: {e}"))?;
        Ok(Self {
            buffer,
            cards,
            table,
            pages,
            tiles,
        })
    }
}

/// Two uint4 masks for each physical or temporary eight-by-eight lighting tile.
struct FCardTileShadowAtlas {
    buffer: ID3D12Resource,
    vectors: u32,
}

impl FCardTileShadowAtlas {
    /// Allocate the tile mask buffer with the same lifetime as its associated lighting.
    fn new(device: &ID3D12Device, size: [u32; 2]) -> Result<Self, String> {
        if size.iter().any(|n| *n == 0 || !n.is_multiple_of(8)) {
            return Err(format!("Invalid tile mask dimensions {size:?}"));
        }
        let vectors = (size[0] / 8)
            .checked_mul(size[1] / 8)
            .and_then(|n| n.checked_mul(2))
            .ok_or_else(|| format!("Tile mask count overflow at {size:?}"))?;
        let buffer = FD3D12DynamicRHI::commit_buffer(
            device,
            vectors as usize * 16,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        )
        .map_err(|e| format!("Allocate tile shadow history for {size:?}: {e}"))?;
        Ok(Self { buffer, vectors })
    }

    /// Expose both halves of the downsample mask as adjacent typed elements.
    fn read_view(&self) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
        D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32G32B32A32_UINT,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_SRV {
                    NumElements: self.vectors,
                    ..Default::default()
                },
            },
        }
    }

    /// Bind a full tile mask output at the shader's typed UAV register.
    fn write_view(&self) -> D3D12_UNORDERED_ACCESS_VIEW_DESC {
        D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32G32B32A32_UINT,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Buffer: D3D12_BUFFER_UAV {
                    NumElements: self.vectors,
                    ..Default::default()
                },
            },
        }
    }
}

/// Intermediate lighting cannot alias physical pages that another thread group still needs.
struct FCardCaptureLightingAtlas {
    direct: ID3D12Resource,
    indirect: ID3D12Resource,
    frames: ID3D12Resource,
    shadow: FCardTileShadowAtlas,
}

impl FCardCaptureLightingAtlas {
    /// Allocate lighting at texel resolution and frame counts at tile resolution.
    fn new(device: &ID3D12Device, size: [u32; 2]) -> Result<Self, String> {
        let image = |extent, format| {
            FSceneTextures::create_image(
                device,
                extent,
                format,
                D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                    | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            )
        };
        Ok(Self {
            direct: image(size, DXGI_FORMAT_R11G11B10_FLOAT)
                .map_err(|e| format!("Allocate capture direct lighting: {e}"))?,
            indirect: image(size, DXGI_FORMAT_R11G11B10_FLOAT)
                .map_err(|e| format!("Allocate capture radiosity: {e}"))?,
            frames: image(size.map(|v| v / 8), DXGI_FORMAT_R8_UNORM)
                .map_err(|e| format!("Allocate capture frame counts: {e}"))?,
            shadow: FCardTileShadowAtlas::new(device, size)
                .map_err(|e| format!("Allocate capture downsample factors: {e}"))?,
        })
    }

    /// Keep texture transitions ordered before the next stage accesses any temporary layer.
    fn transition(
        &self,
        list: &ID3D12GraphicsCommandList,
        from: D3D12_RESOURCE_STATES,
        to: D3D12_RESOURCE_STATES,
    ) {
        for image in [&self.direct, &self.indirect, &self.frames] {
            FD3D12DynamicRHI::transition(list, image, from, to);
        }
    }
}

/// Match the direct shadow dispatch's two packed parameter vectors.
#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters)]
struct FCardShadowParameters {
    mesh_section_visibility_test: u32,
    max_iterations: u32,
    shadow_ray_bias: f32,
    force_two_sided: u32,
    max_trace_distance: f32,
    end_bias: f32,
    lights: [u32; 2],
}

impl FCardShadowParameters {
    /// Validate the near-field trace interval before binding the hardware shadow permutation.
    fn new(
        settings: rhi::FRHILumenRayTracingSettings,
        max_trace_distance: f32,
        lights: [u32; 2],
    ) -> Result<Self, String> {
        let [shadow_ray_bias, end_bias] = settings.direct_shadow_bias;
        if !max_trace_distance.is_finite()
            || max_trace_distance <= 0.
            || !shadow_ray_bias.is_finite()
            || !end_bias.is_finite()
        {
            return Err(format!(
                "Invalid trace distance {max_trace_distance} or shadow biases {:?}",
                settings.direct_shadow_bias
            ));
        }
        let card_settings = rhi::FRHILumenRayTracingSettings {
            mode: rhi::ERHIAvoidSelfIntersectionsMode::Disabled,
            ..settings
        };
        Ok(Self {
            mesh_section_visibility_test: u32::from(settings.mesh_section_visibility_test),
            max_iterations: card_settings
                .traversal_word(false)
                .map_err(|e| format!("Encode card shadow traversal: {e}"))?,
            shadow_ray_bias: shadow_ray_bias.max(0.),
            force_two_sided: u32::from(settings.force_two_sided_shadows),
            max_trace_distance,
            end_bias,
            lights,
        })
    }
}

pub(super) struct FCardLightingParameters<'a> {
    pub traversal: rhi::FRHILumenRayTracingSettings,
    pub constants: [u32; 8],
    pub count: u32,
    pub lights: [u32; 2],
    pub slots: &'a [u32],
}

/// Use one bounded batch so even eight light tiles per card fit a one-dimensional dispatch.
struct FCardDirectLightingDispatch {
    work: ID3D12Resource,
    indirect: ID3D12Resource,
    signature: ID3D12CommandSignature,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
enum ECardLightingStage {
    Clear,
    BuildLightTiles,
    ComputeLightTileOffsetsPerLight,
    InitializeLightTileIndirectArgs,
    CompactLightTiles,
    ShadowMaskFromLightAttenuation,
    TraceArguments,
    HardwareRayTracing,
    BatchDirectLighting,
}

impl ECardLightingStage {
    const STAGES: [Self; 9] = [
        Self::Clear,
        Self::BuildLightTiles,
        Self::ComputeLightTileOffsetsPerLight,
        Self::InitializeLightTileIndirectArgs,
        Self::CompactLightTiles,
        Self::ShadowMaskFromLightAttenuation,
        Self::TraceArguments,
        Self::HardwareRayTracing,
        Self::BatchDirectLighting,
    ];

    /// Name the RDG operation independently of the shared compute permutation.
    fn event(self) -> &'static str {
        match self {
            Self::Clear => "ClearLightTileAllocators",
            Self::BuildLightTiles => "BuildLightTiles",
            Self::ComputeLightTileOffsetsPerLight => "ComputeLightTileOffsetsPerLight",
            Self::InitializeLightTileIndirectArgs => "InitializeLightTileIndirectArgs",
            Self::CompactLightTiles => "CompactLightTiles",
            Self::ShadowMaskFromLightAttenuation => "ShadowMaskFromLightAttenuationPass",
            Self::TraceArguments => "FLumenDirectLightingHardwareRayTracingIndirectArgsCS",
            Self::HardwareRayTracing => "LumenDirectLightingHardwareRayTracingCS",
            Self::BatchDirectLighting => "LumenCardBatchDirectLighting",
        }
    }

    /// Report the producer dependencies of each pass in the offline frame.
    fn inputs(self) -> &'static [&'static str] {
        match self {
            Self::Clear => &[],
            Self::BuildLightTiles => &[
                "Lumen.CardTiles",
                "Lumen.Cards",
                "Lumen.PageBuffer",
                "Lumen.SurfaceCache.Depth",
                "Lumen.DirectLighting.Lights",
                "Lumen.DirectLighting.LightInfluenceSpheres",
                "Scene",
            ],
            Self::ComputeLightTileOffsetsPerLight => {
                &["Lumen.DirectLighting.LightTileAllocatorPerLight"]
            }
            Self::InitializeLightTileIndirectArgs => &[
                "Lumen.DirectLighting.LightTileAllocator",
                "Lumen.DirectLighting.LightTileAllocatorPerLight",
            ],
            Self::CompactLightTiles => &[
                "Lumen.CardTiles",
                "Lumen.DirectLighting.LightTiles",
                "Lumen.DirectLighting.LightTileOffsetsPerLight",
                "Lumen.DirectLighting.LightTileOffsetNumPerCardTile",
                "Lumen.DirectLighting.DispatchLightTilesIndirectArgs",
            ],
            Self::ShadowMaskFromLightAttenuation => &[
                "Lumen.DirectLighting.CompactedLightTiles",
                "Lumen.DirectLighting.DispatchTilesPerLightIndirectArgs",
                "Lumen.DirectLighting.LightTileOffsetsPerLight",
                "Lumen.SurfaceCache.Depth",
                "Lumen.SurfaceCache.Normal",
                "Lumen.DirectLighting.Lights",
                "Scene",
            ],
            Self::TraceArguments => &["Lumen.DirectLighting.ShadowTraceAllocator"],
            Self::HardwareRayTracing => &[
                "Lumen.DirectLighting.ShadowTraces",
                "Lumen.DirectLighting.ShadowTraceAllocator",
                "Lumen.DirectLighting.CompactedLightTiles",
                "Lumen.DirectLighting.ShadowTraceIndirectArgs",
                "Lumen.DirectLighting.AttenuationMaskTiles",
                "Lumen.SurfaceCache.Depth",
                "Lumen.SurfaceCache.Normal",
                "Lumen.DirectLighting.Lights",
                "Scene",
            ],
            Self::BatchDirectLighting => &[
                "Lumen.CardTiles",
                "Lumen.Cards",
                "Lumen.PageBuffer",
                "Lumen.CardPageUpdateDataBuffer",
                "Lumen.SurfaceCache.Depth",
                "Lumen.SurfaceCache.Albedo",
                "Lumen.SurfaceCache.Normal",
                "Lumen.SurfaceCache.Emissive",
                "Lumen.SceneIndirectLighting",
                "Lumen.DirectLighting.LightTilesPerCardTile",
                "Lumen.DirectLighting.LightTileOffsetNumPerCardTile",
                "Lumen.DirectLighting.Lights",
                "Lumen.DirectLighting.ShadowMaskTiles",
                "Scene",
            ],
        }
    }

    /// Refer to the current work interval when multiple batches reuse a queue.
    fn begin(self, dump: &mut dump_gpu::FDump, first: u32) {
        if !dump.active() {
            return;
        }
        let path = format!("LumenScene/DirectLighting/{}", self.event());
        if first == 0 {
            dump.begin(&path, self.inputs());
            return;
        }
        let names: Vec<_> = self
            .inputs()
            .iter()
            .map(|&name| {
                if name.starts_with("Lumen.DirectLighting.")
                    && !matches!(
                        name,
                        "Lumen.DirectLighting.Lights"
                            | "Lumen.DirectLighting.LightInfluenceSpheres"
                    )
                {
                    format!("{name}.Batch{first}")
                } else {
                    name.to_owned()
                }
            })
            .collect();
        let inputs: Vec<_> = names.iter().map(String::as_str).collect();
        dump.begin(&path, &inputs);
    }

    /// Select an indirect record for the passes whose work count is only known on the GPU.
    fn argument(self) -> Option<u64> {
        let stride = std::mem::size_of::<D3D12_DISPATCH_ARGUMENTS>() as u64;
        match self {
            Self::CompactLightTiles => Some(stride),
            Self::HardwareRayTracing => Some(2 * stride),
            _ => None,
        }
    }

    /// Select the dispatch size for a pass driven directly by the card stream.
    fn groups(self, tiles: u32) -> u32 {
        match self {
            Self::BuildLightTiles | Self::BatchDirectLighting => tiles,
            _ => 1,
        }
    }
}

impl FCardDirectLightingDispatch {
    const SAMPLES: u32 = 8;
    const BATCH: u32 = 65535 / Self::SAMPLES;
    const MAX_LIGHTS: u32 = 1 << 14;
    const BATCHABLE: u32 = 3;
    const HEADER: u32 = 8;
    const ARGUMENT_OFFSET: u64 = 2 * 8;
    const ARGUMENT_BYTES: usize = 3 * std::mem::size_of::<D3D12_DISPATCH_ARGUMENTS>();

    /// Bound transient storage by one card batch independent of the persistent atlas size.
    fn capacity() -> usize {
        let tiles = Self::BATCH * Self::SAMPLES;
        let bins = Self::MAX_LIGHTS + Self::BATCHABLE;
        let light_tiles = tiles * 3;
        let masks = tiles * 8;
        let traces = tiles * 32;
        let rows = Self::HEADER + bins * 6 + Self::BATCH + light_tiles + masks + traces;
        rows as usize * 8
    }

    /// Retain the light allocator, compaction buffers, mask and trace queue across frames.
    fn new(device: &ID3D12Device) -> Result<Self, String> {
        let work = FD3D12DynamicRHI::commit_buffer(
            device,
            Self::capacity(),
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        )
        .map_err(|e| format!("Allocate direct lighting queues: {e}"))?;
        let indirect = FD3D12DynamicRHI::commit_buffer(
            device,
            Self::ARGUMENT_BYTES + 16 * (Self::MAX_LIGHTS + Self::BATCHABLE) as usize,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_FLAG_NONE,
            D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT,
        )
        .map_err(|e| format!("Allocate light tile dispatch arguments: {e}"))?;
        let signature = FD3D12DynamicRHI::dispatch_signature(device)
            .map_err(|e| format!("Bind light queue dispatch signature: {e}"))?;
        Ok(Self {
            work,
            indirect,
            signature,
        })
    }

    /// Copy generated group counts into a dedicated argument resource before indirect execution.
    fn publish(&self, list: &ID3D12GraphicsCommandList, bins: u32) {
        let uav = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let source = D3D12_RESOURCE_STATE_COPY_SOURCE;
        let args = D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT;
        let dest = D3D12_RESOURCE_STATE_COPY_DEST;
        FD3D12DynamicRHI::transition(list, &self.work, uav, source);
        FD3D12DynamicRHI::transition(list, &self.indirect, args, dest);
        #[allow(unsafe_code)]
        // SAFETY: The header contains three adjacent dispatch records beginning at byte sixteen.
        unsafe {
            list.CopyBufferRegion(
                &self.indirect,
                0,
                &self.work,
                Self::ARGUMENT_OFFSET,
                Self::ARGUMENT_BYTES as u64,
            );
            if bins > 0 {
                let bytes = 16 * u64::from(bins);
                list.CopyBufferRegion(
                    &self.indirect,
                    Self::ARGUMENT_BYTES as u64,
                    &self.work,
                    8 * u64::from(Self::HEADER) + bytes,
                    bytes,
                );
            }
        }
        FD3D12DynamicRHI::transition(list, &self.indirect, dest, args);
        FD3D12DynamicRHI::transition(list, &self.work, source, uav);
    }

    /// Reuse immutable scene row addresses and publish the active card range.
    fn bind(&self, list: &ID3D12GraphicsCommandList, constants: [u32; 8], count: u32) {
        #[allow(unsafe_code)]
        // SAFETY: The queue is retained by the physical atlas and both constant ranges belong to the deferred root.
        unsafe {
            list.SetComputeRootUnorderedAccessView(5, self.work.GetGPUVirtualAddress());
            list.SetComputeRoot32BitConstants(4, 8, constants.as_ptr().cast(), 0);
            list.SetComputeRoot32BitConstant(14, count, 8);
        }
    }

    /// Run one stage with its exact direct or GPU-allocated dispatch extent.
    fn execute(
        &self,
        list: &ID3D12GraphicsCommandList,
        stage: ECardLightingStage,
        count: u32,
        bins: u32,
    ) {
        #[allow(unsafe_code)]
        // SAFETY: All indirect offsets are multiples of the command stride inside the prepared buffer.
        unsafe {
            list.SetComputeRoot32BitConstant(14, stage as u32, 11);
            if let Some(offset) = stage.argument() {
                list.ExecuteIndirect(&self.signature, 1, &self.indirect, offset, None, 0);
            } else {
                list.Dispatch(stage.groups(count), 1, 1);
            }
        }
        if matches!(
            stage,
            ECardLightingStage::InitializeLightTileIndirectArgs
                | ECardLightingStage::TraceArguments
        ) {
            self.publish(
                list,
                if stage == ECardLightingStage::InitializeLightTileIndirectArgs {
                    bins
                } else {
                    0
                },
            );
        } else {
            FSceneTextures::order(list);
        }
    }

    /// Read the final queue once while retaining the producer identities of its logical planes.
    fn capture(&self, dump: &mut dump_gpu::FDump, count: u32, first: u32) -> Result<(), String> {
        if !dump.active() {
            return Ok(());
        }
        let rows = Self::HEADER
            + 6 * (Self::MAX_LIGHTS + Self::BATCHABLE)
            + count
            + count * Self::SAMPLES * 43;
        dump.buffer(
            &format!("CardDirectLighting{first}"),
            &self.work,
            "CardDirectLighting",
            [rows, 1],
        )
        .map_err(|e| format!("Capture card work for {first}..{}: {e}", first + count))
    }

    /// Run the attenuation permutation over each populated bucket with an independent GPU count.
    fn shadow_masks(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipelines: &[ID3D12PipelineState; 2],
        slots: &[u32],
    ) {
        #[allow(unsafe_code)]
        // SAFETY: Every slot index was validated before recording and addresses one aligned dispatch.
        unsafe {
            list.SetPipelineState(&pipelines[1]);
            for &slot in slots {
                list.SetComputeRoot32BitConstant(14, slot, 0);
                let offset = Self::ARGUMENT_BYTES as u64 + 16 * u64::from(slot);
                list.ExecuteIndirect(&self.signature, 1, &self.indirect, offset, None, 0);
            }
            list.SetPipelineState(&pipelines[0]);
        }
        FSceneTextures::order(list);
    }

    /// Complete each light queue before its memory is reused by the next card range.
    fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipelines: &[ID3D12PipelineState; 2],
        parameters: FCardLightingParameters<'_>,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let FCardLightingParameters {
            mut constants,
            count,
            lights,
            slots,
            traversal,
        } = parameters;
        if lights[1] > Self::MAX_LIGHTS
            || slots
                .iter()
                .any(|&slot| slot >= lights[1] + Self::BATCHABLE)
        {
            return Err(format!(
                "Invalid direct lighting buckets for {} lights",
                lights[1]
            ));
        }
        let max_per_tile = lights[1].clamp(1, Self::SAMPLES);
        let limit = Self::BATCH.min(65535 / (2 * max_per_tile));
        let mut first = 0;
        while first < count {
            let size = (count - first).min(limit);
            constants[3] = first;
            self.bind(list, constants, size);
            for stage in ECardLightingStage::STAGES {
                stage.begin(dump, first);
                if stage == ECardLightingStage::ShadowMaskFromLightAttenuation {
                    self.shadow_masks(list, pipelines, slots);
                    if dump.active() {
                        let rows = Self::HEADER
                            + 6 * (lights[1] + Self::BATCHABLE)
                            + size
                            + size * Self::SAMPLES * 11;
                        dump.buffer(
                            &format!("CardAttenuation{first}"),
                            &self.work,
                            "CardAttenuation",
                            [rows, 1],
                        )
                        .map_err(|e| format!("Read attenuation masks: {e}"))?;
                    }
                    #[allow(unsafe_code)]
                    // SAFETY: Restore the section visibility flag overwritten per bucket before tracing.
                    unsafe {
                        list.SetComputeRoot32BitConstant(
                            14,
                            u32::from(traversal.mesh_section_visibility_test),
                            0,
                        );
                    }
                } else {
                    self.execute(list, stage, size, lights[1] + Self::BATCHABLE);
                }
                dump.end();
            }
            self.capture(dump, size, first)
                .map_err(|e| format!("Read direct lighting: {e}"))?;
            first += size;
        }
        #[allow(unsafe_code)]
        // SAFETY: The next deferred stage inherits the original inactive pass selector.
        unsafe {
            list.SetComputeRoot32BitConstant(14, 0, 11);
            list.SetComputeRoot32BitConstant(14, 0, 8);
        }
        Ok(())
    }
}

pub(super) struct FSurfaceCacheAtlas {
    pub(super) compression: rhi::ESurfaceCacheCompression,
    direct: FCardDirectLightingDispatch,
    shadow: FCardTileShadowAtlas,
    dispatch: FCardRadiosityDispatch,
    pub(super) radiosity: rhi::FRHIRadiosityParameters,
    pub(super) size: [u32; 2],
    images: [ID3D12Resource; 13],
    hit_distance: Option<ID3D12Resource>,
    fresh_probes: [bool; 6],
    rtv: ID3D12DescriptorHeap,
    stride: usize,
}

impl FSurfaceCacheAtlas {
    /// Compressed material layers remain sampled outside the block encoder.
    fn is_compressed(&self) -> bool {
        self.compression != rhi::ESurfaceCacheCompression::Disabled
    }

    /// Keep depth uncompressed and store only the three material channels in BC blocks.
    fn formats(compressed: bool) -> [DXGI_FORMAT; 4] {
        if compressed {
            [
                Self::FORMATS[0],
                DXGI_FORMAT_BC7_UNORM,
                DXGI_FORMAT_BC5_UNORM,
                DXGI_FORMAT_BC6H_UF16,
            ]
        } else {
            Self::FORMATS
        }
    }

    const FORMATS: [DXGI_FORMAT; 4] = [
        DXGI_FORMAT_R16_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R8G8_UNORM,
        DXGI_FORMAT_R11G11B10_FLOAT,
    ];

    const RADIOSITY_FORMATS: [DXGI_FORMAT; 7] = [
        DXGI_FORMAT_R11G11B10_FLOAT,
        DXGI_FORMAT_R8_UNORM,
        DXGI_FORMAT_R11G11B10_FLOAT,
        DXGI_FORMAT_R11G11B10_FLOAT,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
    ];

    /// Respect the device texture dimension limit before allocating any layers.
    fn radiosity_extents(layout: rhi::FRHIRadiosityLayout) -> Result<[[u32; 2]; 7], String> {
        let rhi::FRHIRadiosityLayout {
            physical,
            history,
            rays,
            probes,
            ..
        } = layout;
        if rays.iter().any(|&n| n > 16384) {
            return Err(format!("Radiosity extent exceeds D3D12 limits: {rays:?}"));
        }
        Ok([physical, history, rays, rays, probes, probes, probes])
    }

    /// Allocate a single transport texture at its sampling resolution.
    fn create_layer(
        device: &ID3D12Device,
        extent: [u32; 2],
        index: usize,
    ) -> Result<ID3D12Resource, String> {
        FSceneTextures::create_image(
            device,
            extent,
            Self::RADIOSITY_FORMATS[index],
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        )
        .map_err(|e| format!("Allocate radiosity layer {index} at {extent:?}: {e}"))
    }

    /// Allocate the distance plane for probe visibility or instrumented traversal.
    fn create_distances(
        device: &ID3D12Device,
        layout: rhi::FRHIRadiosityLayout,
        radiosity: rhi::FRHIRadiosityParameters,
    ) -> Result<Option<ID3D12Resource>, String> {
        Ok(if radiosity.needs_hit_distance() {
            Some(
                FSceneTextures::create_image(
                    device,
                    layout.rays,
                    DXGI_FORMAT_R16_FLOAT,
                    D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                        | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                )
                .map_err(|e| {
                    format!("Allocate radiosity hit distances at {:?}: {e}", layout.rays)
                })?,
            )
        } else {
            None
        })
    }

    /// Rebuild the target descriptors for a mixed set of retained and fresh layers.
    fn targets(
        device: &ID3D12Device,
        images: &[ID3D12Resource; 13],
        hit_distance: Option<&ID3D12Resource>,
        compressed: bool,
    ) -> Result<(ID3D12DescriptorHeap, usize), String> {
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            NumDescriptors: images.len() as u32 + u32::from(hit_distance.is_some()),
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
            NodeMask: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The heap contains one matching target descriptor per retained layer.
        let (rtv, stride) = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Create physical card targets: {e}"))?;
            let stride = device.GetDescriptorHandleIncrementSize(desc.Type) as usize;
            let mut slot = heap.GetCPUDescriptorHandleForHeapStart();
            for (index, image) in images.iter().chain(hit_distance).enumerate() {
                if !compressed || !(1..=3).contains(&index) {
                    device.CreateRenderTargetView(image, None, slot);
                }
                slot.ptr += stride;
            }
            (heap, stride)
        };
        Ok((rtv, stride))
    }

    /// Resize only the probe resources whose native atlas descriptions no longer match.
    pub(super) fn register_radiosity(
        &mut self,
        device: &ID3D12Device,
        next: rhi::FRHIRadiosityParameters,
    ) -> Result<(), String> {
        self.fresh_probes = [false; 6];
        if self.radiosity.compatible_atlas(next) {
            self.radiosity = next;
            return Ok(());
        }
        let layout = next
            .layout(self.size)
            .map_err(|e| format!("Validate changed probe grid: {e}"))?;
        let previous = self.dispatch.layout;
        let old = Self::radiosity_extents(previous)
            .map_err(|e| format!("Inspect retained transport: {e}"))?;
        let extents =
            Self::radiosity_extents(layout).map_err(|e| format!("Inspect new transport: {e}"))?;
        let mut images = self.images.clone();
        let restart = !self.radiosity.enabled && next.enabled;
        for (offset, image) in images[8..].iter_mut().enumerate() {
            let layer = offset + 2;
            if restart || old[layer] != extents[layer] {
                *image = Self::create_layer(device, extents[layer], layer)
                    .map_err(|e| format!("Replace probe target: {e}"))?;
                self.fresh_probes[offset] = true;
            }
        }
        let hit_distance = if next.needs_hit_distance()
            && previous.rays == layout.rays
            && self.hit_distance.is_some()
        {
            self.hit_distance.clone()
        } else {
            self.fresh_probes[5] = next.needs_hit_distance();
            Self::create_distances(device, layout, next)
                .map_err(|e| format!("Resize visibility: {e}"))?
        };
        let (rtv, stride) =
            Self::targets(device, &images, hit_distance.as_ref(), self.is_compressed())
                .map_err(|e| format!("Refresh probe target views: {e}"))?;
        if previous != layout {
            self.dispatch = FCardRadiosityDispatch::new(device, layout)
                .map_err(|e| format!("Resize probe tile dispatch: {e}"))?;
        }
        self.images = images;
        self.hit_distance = hit_distance;
        self.rtv = rtv;
        self.stride = stride;
        self.radiosity = next;
        Ok(())
    }

    /// Initialize fresh resources even on frames without material captures.
    pub(super) fn clear_new_probes(&self, list: &ID3D12GraphicsCommandList) {
        for (index, &fresh) in self.fresh_probes.iter().enumerate() {
            if !fresh {
                continue;
            }
            let clear = if index == 5 {
                self.radiosity.max_trace_distance.min(65504.)
            } else {
                0.
            };
            #[allow(unsafe_code)]
            // SAFETY: Fresh targets have a live RTV in the same slot and begin in render-target state.
            unsafe {
                let mut handle = self.rtv.GetCPUDescriptorHandleForHeapStart();
                handle.ptr += (8 + index) * self.stride;
                list.ClearRenderTargetView(handle, &[clear; 4], None);
            }
        }
    }

    /// Allocate persistent card material, lighting, temporal and per-probe targets.
    pub(super) fn new(
        device: &ID3D12Device,
        size: [u32; 2],
        radiosity: rhi::FRHIRadiosityParameters,
        compression: rhi::ESurfaceCacheCompression,
    ) -> Result<Self, String> {
        let compressed = compression != rhi::ESurfaceCacheCompression::Disabled;
        if size.iter().any(|&n| n == 0 || n > 8192) {
            return Err(format!("Invalid physical card atlas {size:?}"));
        }
        let layout = radiosity
            .layout(size)
            .map_err(|e| format!("Compute probe extents: {e}"))?;
        let extents = Self::radiosity_extents(layout)
            .map_err(|e| format!("Create surface cache layout: {e}"))?;
        let layer = |i: usize| Self::create_layer(device, extents[i], i);
        let lighting = || {
            FSceneTextures::create_image(
                device,
                size,
                DXGI_FORMAT_R11G11B10_FLOAT,
                D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                    | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            )
        };
        let [d, a, n, e] = Self::formats(compressed).map(|format| {
            if compression == rhi::ESurfaceCacheCompression::UAVAliasing
                && format != Self::FORMATS[0]
            {
                FD3D12DynamicRHI::surface_uav_texture(device, size, format)
            } else if compressed && format != Self::FORMATS[0] {
                FD3D12DynamicRHI::surface_texture(device, size, format, false)
            } else {
                FSceneTextures::image(device, size, format)
            }
        });
        let images = [
            d.map_err(|e| format!("Allocate surface depth: {e}"))?,
            a.map_err(|e| format!("Allocate surface albedo: {e}"))?,
            n.map_err(|e| format!("Allocate surface normals: {e}"))?,
            e.map_err(|e| format!("Allocate surface emissive: {e}"))?,
            lighting().map_err(|e| format!("Allocate direct lighting atlas: {e}"))?,
            lighting().map_err(|e| format!("Allocate final lighting atlas: {e}"))?,
            layer(0)?,
            layer(1)?,
            layer(2)?,
            layer(3)?,
            layer(4)?,
            layer(5)?,
            layer(6)?,
        ];
        let hit_distance = Self::create_distances(device, layout, radiosity)
            .map_err(|e| format!("Prepare probe visibility: {e}"))?;
        let (rtv, stride) = Self::targets(device, &images, hit_distance.as_ref(), compressed)
            .map_err(|e| format!("Prepare surface target views: {e}"))?;
        let direct = FCardDirectLightingDispatch::new(device)
            .map_err(|e| format!("Create card light queues: {e}"))?;
        let dispatch = FCardRadiosityDispatch::new(device, layout)
            .map_err(|e| format!("Create radiosity work queue: {e}"))?;

        Ok(Self {
            compression,
            shadow: FCardTileShadowAtlas::new(device, size)
                .map_err(|e| format!("Prepare physical shadow masks: {e}"))?,
            size,
            radiosity,
            images,
            hit_distance,
            direct,
            fresh_probes: [false; 6],
            dispatch,
            rtv,
            stride,
        })
    }

    /// Set up one instance of the mounted six-vertex rectangle shader per mapped page.
    pub(super) fn copy(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &FCardCopyPipeline,
        source: &FCardCaptureAtlas,
        bindings: &FCardCopyBindings,
        clear: bool,
    ) {
        let [w, h] = self.size;
        let constants = self.rectangle_constants(source);
        source.transition(list, true);
        #[allow(unsafe_code)]
        // SAFETY: The descriptor table, rectangle buffer and four source textures survive submission.
        unsafe {
            list.SetGraphicsRootSignature(&pipeline.root);
            list.SetDescriptorHeaps(&[Some(bindings.heap.clone())]);
            let mut slot = bindings.heap.GetGPUDescriptorHandleForHeapStart();
            list.SetGraphicsRootDescriptorTable(0, slot);
            slot.ptr += 2 * bindings.stride;
            list.SetGraphicsRootDescriptorTable(1, slot);
            list.SetGraphicsRoot32BitConstants(2, 7, constants.as_ptr().cast(), 0);
            FCardCopyPipeline::set_viewport(list, [w, h]);
            let mut target = self.rtv.GetCPUDescriptorHandleForHeapStart();
            if clear && self.hit_distance.is_some() {
                let mut hit = target;
                hit.ptr += self.images.len() * self.stride;
                list.ClearRenderTargetView(
                    hit,
                    &[self.radiosity.max_trace_distance.min(65504.); 4],
                    None,
                );
            }
            for (layer, state) in pipeline.layers.iter().enumerate() {
                if self.is_compressed() && layer != 0 {
                    target.ptr += self.stride;
                    continue;
                }
                list.OMSetRenderTargets(1, Some(&target), false, None);
                if clear {
                    let value = if layer == 0 {
                        [1., 0., 0., 0.]
                    } else {
                        [0.; 4]
                    };
                    list.ClearRenderTargetView(target, &value, None);
                }
                list.SetPipelineState(state);
                list.DrawInstanced(6, bindings.count, 0, 0);
                target.ptr += self.stride;
            }
            for rects in bindings.lighting_clear.lighting_layers() {
                if clear {
                    list.ClearRenderTargetView(target, &[0.; 4], None);
                } else {
                    // Use one contiguous region per clear to avoid driver-side rectangle arrays.
                    for rect in rects {
                        list.ClearRenderTargetView(
                            target,
                            &[0.; 4],
                            Some(std::slice::from_ref(rect)),
                        );
                    }
                }
                target.ptr += self.stride;
            }
        }
    }

    /// Build light lists, trace their masks and publish the two persistent lighting layers.
    pub(super) fn shade_tiles(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipelines: &[ID3D12PipelineState; 2],
        parameters: FCardLightingParameters<'_>,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let lights = parameters.lights;
        if parameters.count == 0 {
            dump.begin(
                "LumenScene/DirectLighting/RetainDirectLighting",
                &["Lumen.CardTiles"],
            );
            dump.end();
        } else {
            for layer in &self.images[4..6] {
                FD3D12DynamicRHI::transition(list, layer, read, write);
            }
            let shadow = FCardShadowParameters::new(
                parameters.traversal,
                self.radiosity.max_trace_distance,
                lights,
            )
            .map_err(|e| format!("Bind card shadow rays: {e}"))?;
            #[allow(unsafe_code)]
            // SAFETY: The eight root constants are copied before returning.
            unsafe {
                list.SetPipelineState(&pipelines[0]);
                list.SetComputeRoot32BitConstants(
                    14,
                    8,
                    bytemuck::bytes_of(&shadow).as_ptr().cast(),
                    0,
                );
            }
            self.direct
                .record(list, pipelines, parameters, dump)
                .map_err(|e| format!("Execute card direct lighting: {e}"))?;
            for layer in &self.images[4..6] {
                FD3D12DynamicRHI::transition(list, layer, write, read);
            }
        }
        self.shadow
            .dump(dump, "Lumen.DirectLighting.TileShadowDownsampleFactorAtlas")
            .map_err(|e| format!("Read adaptive shadow history: {e}"))?;
        dump.texture("Lumen.SceneDirectLighting", &self.images[4], read)
            .map_err(|e| format!("Dump direct lighting: {e}"))?;
        Ok(())
    }

    /// Resolve the graph identity against the atlas retained through the frame fence.
    fn radiosity_resource(
        &self,
        binding: rhi::ERHIRadiosityBinding,
    ) -> Result<&ID3D12Resource, String> {
        use rhi::{ERHIRadiosityBinding as B, ERHIRadiosityTexture as T};
        match binding {
            B::TileQueue => Ok(&self.dispatch.tiles),
            B::Arguments => Ok(&self.dispatch.arguments),
            B::Texture(T::HitDistance) => self
                .hit_distance
                .as_ref()
                .ok_or_else(|| "Missing probe occlusion atlas".to_owned()),
            B::Texture(layer) => self
                .images
                .get(layer as usize)
                .ok_or_else(|| format!("Unknown surface cache layer {layer:?}")),
        }
    }

    /// Apply resource transitions before binding the shader that consumes each version.
    fn transition_radiosity(
        &self,
        list: &ID3D12GraphicsCommandList,
        context: &render_core::render_graph_pass::FRDGPassContext<'_>,
        command: rhi::FRHIRadiosityCommand,
    ) -> Result<(), String> {
        for transition in context.transitions {
            let binding = command
                .binding(transition.resource)
                .map_err(|e| format!("Resolve {} transition: {e}", context.name))?;
            let resource = self
                .radiosity_resource(binding)
                .map_err(|e| format!("Resolve {} storage: {e}", binding.name()))?;
            FD3D12DynamicRHI::compute_barrier(list, resource, transition).map_err(|e| {
                format!("Transition {} before {}: {e}", binding.name(), context.name)
            })?;
        }
        Ok(())
    }

    /// Include scene table dependencies alongside the actual graph reads in the offline pass tree.
    fn begin_radiosity(
        dump: &mut dump_gpu::FDump,
        context: &render_core::render_graph_pass::FRDGPassContext<'_>,
        command: rhi::FRHIRadiosityCommand,
    ) -> Result<(), String> {
        use rhi::ERHIRadiosityPass as P;
        if !dump.active() {
            return Ok(());
        }
        let mut inputs = Vec::with_capacity(context.bindings.len() + 8);
        for parameter in context.bindings {
            if parameter.requires_input {
                let binding = command
                    .binding(parameter.resource)
                    .map_err(|e| format!("Capture {} dependencies: {e}", context.name))?;
                inputs.push(binding.name());
            }
        }
        if matches!(command.stage, P::Build | P::Integrate) {
            inputs.push("Lumen.Radiosity.CardTiles");
        }
        if matches!(
            command.stage,
            P::Build | P::Trace | P::Filter | P::Convert | P::Integrate
        ) {
            inputs.extend([
                "Lumen.Cards",
                "Lumen.PageBuffer",
                "Lumen.CardPageUpdateDataBuffer",
            ]);
        }
        if command.stage == P::Trace {
            inputs.extend([
                "FRayTracingScene::InstanceBuffer",
                "InlineRayTracingBindingData",
                "Lumen.MeshCards",
                "Lumen.PageTable",
                "Lumen.SceneInstanceIndexToMeshCardsIndexBuffer",
                "PreviousEyeAdaptationBuffer",
            ]);
        }
        dump.begin(&format!("LumenScene/Radiosity/{}", context.name), &inputs);
        Ok(())
    }

    /// Snapshot a persistent layer in its current state before the graph's next transition.
    fn capture_radiosity(
        &self,
        dump: &mut dump_gpu::FDump,
        stage: rhi::ERHIRadiosityPass,
        state: D3D12_RESOURCE_STATES,
    ) -> Result<(), String> {
        if !dump.active() && !dump.checking_histories() {
            return Ok(());
        }
        for &layer in stage.outputs(self.hit_distance.is_some()) {
            let texture = self
                .radiosity_resource(rhi::ERHIRadiosityBinding::Texture(layer))
                .map_err(|e| format!("Find {} output: {e}", layer.name()))?;
            dump.texture(layer.name(), texture, state)
                .map_err(|e| format!("Read {} output: {e}", layer.name()))?;
        }
        Ok(())
    }

    /// Expose the retained lighting planes even on a frame with no eligible indirect tiles.
    fn capture_idle_radiosity(&self, dump: &mut dump_gpu::FDump) -> Result<(), String> {
        use rhi::ERHIRadiosityPass as P;
        for stage in [P::Trace, P::Filter, P::Convert, P::Integrate] {
            if stage == P::Filter && self.radiosity.filter_kernel == 0 {
                continue;
            }
            self.capture_radiosity(dump, stage, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)
                .map_err(|e| format!("Read retained {stage:?} planes: {e}"))?;
        }
        Ok(())
    }

    /// Record the compacted transport graph without synchronizing the GPU counter to the CPU.
    pub(super) fn update_radiosity(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipelines: &[ID3D12PipelineState; 7],
        constants: &FRadiosityTexelTraceParameters,
        allocator: &mut render_core::render_graph_allocator::FRDGAllocator,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        use rhi::ERHIRadiosityPass as P;
        let tiles = constants.tile_count();
        if tiles == 0 {
            return self
                .capture_idle_radiosity(dump)
                .map_err(|e| format!("Capture idle surface cache: {e}"));
        }
        let layout = self.dispatch.layout;
        let work = layout
            .dispatch_capacity(tiles)
            .map_err(|e| format!("Validate probe work queue: {e}"))?;
        self.radiosity
            .execute_graph(
                allocator,
                layout,
                self.is_compressed(),
                |context, command| {
                    self.transition_radiosity(list, &context, command)
                        .map_err(|e| format!("Prepare {}: {e}", context.name))?;
                    dump.graph_pass("LumenScene/Radiosity", &context);
                    let Some(index) = command.stage.pipeline() else {
                        return Ok(());
                    };
                    let pipeline = pipelines
                        .get(index)
                        .ok_or_else(|| format!("Missing radiosity pipeline {index}"))?;
                    Self::begin_radiosity(dump, &context, command)
                        .map_err(|e| format!("Open {}: {e}", context.name))?;
                    if let Some(slot) = command.stage.argument_slot() {
                        self.dispatch.execute(list, pipeline, slot);
                    } else {
                        if command.stage == P::Clear {
                            constants.bind(list);
                        }
                        let groups = if command.stage == P::Build {
                            tiles.div_ceil(64)
                        } else {
                            1
                        };
                        FCardRadiosityDispatch::dispatch_direct(list, pipeline, groups);
                    }
                    dump.end();
                    self.dispatch
                        .capture_work(dump, command.stage, work)
                        .map_err(|e| format!("Capture {} queue: {e}", context.name))?;
                    self.capture_radiosity(
                        dump,
                        command.stage,
                        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    )
                    .map_err(|e| format!("Capture {} planes: {e}", context.name))
                },
            )
            .map_err(|e| format!("Submit surface cache transport: {e}"))?;
        Ok(())
    }

    /// Read decoded texels for compressed layers and the native storage for all other layers.
    fn dump_material(
        &self,
        dump: &mut dump_gpu::FDump,
        pipeline: &FCardCopyPipeline,
        index: usize,
        name: &str,
    ) -> Result<(), String> {
        let image = &self.images[index];
        if self.is_compressed() && (1..=3).contains(&index) {
            dump.compressed_texture(name, image, &pipeline.compression.staging)
                .map_err(|e| format!("Decode material texture {name}: {e}"))
        } else {
            dump.texture(name, image, D3D12_RESOURCE_STATE_RENDER_TARGET)
                .map_err(|e| format!("Read material texture {name}: {e}"))
        }
    }

    /// Write compressed blocks directly into their physical page locations through castable views.
    fn compress_in_place(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &FCardCompressionPipeline,
        source: &FCardCaptureAtlas,
        bindings: &FCardCopyBindings,
        dump: &mut dump_gpu::FDump,
        new_atlas: bool,
    ) {
        let encoder = FCardBlockEncoder {
            list,
            bindings,
            pipeline,
            direct: true,
            source_size: source.size.map(|n| n / 4),
            size: self.size.map(|n| n / 4),
        };
        let names = ["Albedo", "Normal", "Emissive"];
        let read = D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let initial = if new_atlas {
            D3D12_RESOURCE_STATE_COMMON
        } else {
            read
        };
        for (index, name) in names.iter().enumerate() {
            let image = &self.images[index + 1];
            FD3D12DynamicRHI::transition(list, image, initial, write);
            if bindings.clear_blocks {
                dump.begin(&format!("LumenScene/ClearCompressedAtlas {name}"), &[]);
                encoder.clear(index);
                dump.end();
            }
        }
        if bindings.clear_blocks {
            FSceneTextures::order(list);
        }
        for (index, name) in names.iter().enumerate() {
            let image = &self.images[index + 1];
            let input = format!("Lumen.CardCapture{name}Atlas");
            dump.begin(
                &format!("LumenScene/CompressToSurfaceCache {name}"),
                &["Lumen.CardPhysicalRects", "Lumen.CardCaptureRects", &input],
            );
            encoder.draw(index);
            dump.end();
            FD3D12DynamicRHI::transition(list, image, write, read);
        }
    }

    /// Keep all untouched pages resident while replacing only freshly captured blocks.
    pub(super) fn compress_materials(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &FCardCopyPipeline,
        source: &FCardCaptureAtlas,
        bindings: &FCardCopyBindings,
        dump: &mut dump_gpu::FDump,
        new_atlas: bool,
    ) -> Result<(), String> {
        if !self.is_compressed() {
            return Ok(());
        }
        if self.compression == rhi::ESurfaceCacheCompression::UAVAliasing {
            self.compress_in_place(
                list,
                &pipeline.compression,
                source,
                bindings,
                dump,
                new_atlas,
            );
            return Ok(());
        }
        let blocks = source
            .blocks
            .as_ref()
            .ok_or("Compressed atlas lacks capture storage")?;
        let encoder = FCardBlockEncoder {
            list,
            bindings,
            pipeline: &pipeline.compression,
            direct: false,
            source_size: source.size.map(|n| n / 4),
            size: source.size.map(|n| n / 4),
        };
        let names = ["Albedo", "Normal", "Emissive"];
        if !bindings.block_clears.is_empty() {
            for (index, name) in names.iter().enumerate() {
                dump.begin(&format!("LumenScene/ClearCompressedAtlas {name}"), &[]);
                encoder.clear(index);
                encoder.transfer(blocks, &self.images[index + 1], &bindings.block_clears);
                dump.end();
            }
        }
        if bindings.block_copies.is_empty() {
            return Ok(());
        }
        for (index, name) in names.iter().enumerate() {
            let input = format!("Lumen.CardCapture{name}Atlas");
            let encoded = format!("Lumen.Compressed{name}Blocks");
            dump.begin(
                &format!("LumenScene/CompressToTemp {name}"),
                &["Lumen.CardCaptureRects", &input],
            );
            encoder.draw(index);
            dump.end();
            dump.texture(&encoded, blocks, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)
                .map_err(|e| format!("Read compressed {name} blocks: {e}"))?;
            dump.begin(
                &format!("LumenScene/CopyTextureRegion {name}"),
                &[&encoded, "Lumen.CardPhysicalRects"],
            );
            encoder.transfer(blocks, &self.images[index + 1], &bindings.block_copies);
            dump.end();
        }
        Ok(())
    }

    /// Snapshot the physical atlas after encoding the new rows of the page table.
    pub(super) fn dump(
        &self,
        dump: &mut dump_gpu::FDump,
        pipeline: &FCardCopyPipeline,
    ) -> Result<(), String> {
        let names = [
            "Lumen.SurfaceCache.Depth",
            "Lumen.SurfaceCache.Albedo",
            "Lumen.SurfaceCache.Normal",
            "Lumen.SurfaceCache.Emissive",
        ];
        for (index, name) in names.into_iter().enumerate() {
            self.dump_material(dump, pipeline, index, name)
                .map_err(|e| format!("Dump {name}: {e}"))?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct FCardLightingClearRects {
    probes: Vec<RECT>,
    rays: Vec<RECT>,
}

impl FCardLightingClearRects {
    /// Combine only touching runs without extending the clear into retained pages.
    fn append_run(regions: &mut Vec<RECT>, next: RECT) {
        if let Some(last) = regions.last_mut() {
            if last.top == next.top && last.bottom == next.bottom && last.right == next.left {
                last.right = next.right;
                return;
            }
            if last.left == next.left && last.right == next.right && last.bottom == next.top {
                last.bottom = next.bottom;
                return;
            }
        }
        regions.push(next);
    }

    /// Translate a physical page into the exact lattice occupied by one radiosity layer.
    fn project(rect: [[u32; 2]; 2], divisor: u32, multiplier: u32) -> RECT {
        let scale = |v: u32| (v / divisor * multiplier) as i32;
        RECT {
            left: scale(rect[0][0]),
            top: scale(rect[0][1]),
            right: scale(rect[1][0]),
            bottom: scale(rect[1][1]),
        }
    }

    /// Prevent recycled atlas storage from contributing unrelated lighting or probe samples.
    fn new(source: &rhi::FRHICardCapture) -> Result<Self, String> {
        let mut result = Self::default();
        if source.reset {
            return Ok(result);
        }
        let params = source.radiosity;
        let spacing = params.probe_spacing;
        params
            .layout(source.atlas_size)
            .map_err(|e| format!("Invalid lighting clear grid: {e}"))?;
        for page in &source.pages {
            if page.retain_in_place {
                if !page.resample_last_lighting {
                    return Err(format!(
                        "Card {} has no previous lighting to retain",
                        page.card_index
                    ));
                }
                continue;
            }
            let rect = page.destination;
            if rect.as_flattened().iter().any(|n| !n.is_multiple_of(8)) {
                return Err(format!(
                    "Misaligned lighting region for card {}: {rect:?}",
                    page.card_index
                ));
            }

            Self::append_run(&mut result.probes, Self::project(rect, spacing, 1));
            Self::append_run(
                &mut result.rays,
                Self::project(rect, spacing, params.hemisphere_resolution),
            );
        }
        Ok(result)
    }

    /// Follow the direct, final, indirect, history, trace, filter and SH target ordering.
    fn lighting_layers(&self) -> [&[RECT]; 9] {
        [
            &[],
            &[],
            &[],
            &[],
            &self.rays,
            &self.rays,
            &self.probes,
            &self.probes,
            &self.probes,
        ]
    }
}

pub(super) struct FCardCopyBindings {
    upload: FCardHistoryUpload,
    reads_history: bool,
    material_copy_count: u32,
    clear_blocks: bool,
    block_copies: Vec<texture_copy::FBlockCopyRegion>,
    block_clears: Vec<texture_copy::FBlockCopyRegion>,
    diffuse_color_boost: f32,
    lighting_clear: FCardLightingClearRects,

    heap: ID3D12DescriptorHeap,
    stride: u64,
    count: u32,
}

impl FCardCopyBindings {
    /// Serialize destination bounds followed by the corresponding capture rectangle array.
    fn rectangles(source: &rhi::FRHICardCapture) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::with_capacity(source.pages.len() * 32);
        for destination in [true, false] {
            for page in &source.pages {
                let (rect, size) = if destination {
                    (page.destination, source.atlas_size)
                } else {
                    (page.rect, source.size)
                };
                for (axis, limit) in size.into_iter().enumerate() {
                    if !rect[0][axis].is_multiple_of(8)
                        || !rect[1][axis].is_multiple_of(8)
                        || rect[1][axis] > limit
                        || rect[0][axis] >= rect[1][axis]
                        || page.destination[1][axis].checked_sub(page.destination[0][axis])
                            != page.rect[1][axis].checked_sub(page.rect[0][axis])
                    {
                        return Err(format!(
                            "Mismatched card copy region {}: {rect:?}",
                            page.page_index
                        ));
                    }
                }
                for v in rect.into_iter().flatten() {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        Ok(bytes)
    }

    /// Upload two typed rectangle arrays and assign consecutive SRVs for the pixel stage.
    pub(super) fn new(
        rhi: &FD3D12DynamicRHI,
        source: &rhi::FRHICardCapture,
        atlas: &FCardCaptureAtlas,
        physical: &FSurfaceCacheAtlas,
        clear: bool,
    ) -> Result<Self, String> {
        let upload = FCardHistoryUpload::new(rhi, source, clear)
            .map_err(|e| format!("Prepare history streams: {e}"))?;
        let count =
            u32::try_from(source.pages.len()).map_err(|e| format!("Count page copies: {e}"))?;

        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: FCardHistoryDescriptors::COUNT,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        let device = &rhi.device;
        #[allow(unsafe_code)]
        // SAFETY: Both typed buffer ranges are contained in the upload and all texture slots are populated.
        unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Create card copy SRVs: {e}"))?;
            let stride = device.GetDescriptorHandleIncrementSize(desc.Type) as usize;
            let mut slot = heap.GetCPUDescriptorHandleForHeapStart();
            for first in [0, count] {
                let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32G32B32A32_UINT,
                    ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_SRV {
                            FirstElement: u64::from(first),
                            NumElements: count,
                            ..Default::default()
                        },
                    },
                };
                device.CreateShaderResourceView(&upload.buffer, Some(&srv), slot);
                slot.ptr += stride;
            }
            for image in &atlas.images {
                device.CreateShaderResourceView(image, None, slot);
                slot.ptr += stride;
            }
            shadow_depth::FShadowDepthAtlas::install(Some(&atlas.depth), device, slot);
            let descriptors = FCardHistoryDescriptors {
                device,
                first: heap.GetCPUDescriptorHandleForHeapStart(),
                stride,
            };
            descriptors
                .addresses(&upload, count)
                .map_err(|e| format!("Bind history inputs: {e}"))?;
            let material_copy_count = if clear {
                0
            } else {
                source
                    .pages
                    .iter()
                    .filter(|p| p.copy_card_index.is_some())
                    .count() as u32
            };
            let mut block_copies = Vec::new();
            let mut block_clears = Vec::new();
            if let Some(blocks) = &atlas.blocks {
                descriptors.write(FCardHistoryDescriptors::BLOCK_OUTPUT, blocks, None);
                if clear {
                    block_clears =
                        texture_copy::FBlockCopyRegion::clear_regions(atlas.size, physical.size)
                            .map_err(|e| format!("Build physical surface clear regions: {e}"))?;
                }
                block_copies.reserve(source.pages.len());
                for page in &source.pages {
                    block_copies.push(
                        texture_copy::FBlockCopyRegion::new(
                            page.rect,
                            page.destination[0],
                            atlas.size,
                            physical.size,
                        )
                        .map_err(|e| {
                            format!("Build block transfer for page {}: {e}", page.page_index)
                        })?,
                    );
                }
            }
            if physical.compression == rhi::ESurfaceCacheCompression::UAVAliasing {
                descriptors.block_outputs(physical);
            }
            if material_copy_count != 0 || atlas.blocks.is_some() {
                descriptors
                    .capture_rectangles(&upload, count)
                    .map_err(|e| format!("Bind capture rectangle pair: {e}"))?;
            }
            if material_copy_count != 0 {
                descriptors
                    .material_sources(physical, &upload)
                    .map_err(|e| format!("Bind previous surface materials: {e}"))?;
            }
            descriptors.resample(physical, &atlas.lighting);
            descriptors.publish(physical, atlas);
            Ok(Self {
                upload,
                material_copy_count,
                clear_blocks: clear,
                block_copies,
                block_clears,
                reads_history: !clear
                    && source.pages.iter().any(|page| page.resample_last_lighting),
                diffuse_color_boost: source.diffuse_color_boost,
                lighting_clear: FCardLightingClearRects::new(source)
                    .map_err(|e| format!("Build page history clears: {e}"))?,

                heap,
                stride: stride as u64,
                count,
            })
        }
    }
}

/// Descriptor tables share a heap so the compute and raster passes can run back to back.
struct FCardHistoryDescriptors<'a> {
    device: &'a ID3D12Device,
    first: D3D12_CPU_DESCRIPTOR_HANDLE,
    stride: usize,
}

impl FCardHistoryDescriptors<'_> {
    const COMPUTE_SRV: u32 = 6;
    const COMPUTE_UAV: u32 = Self::COMPUTE_SRV + 9;
    const PIXEL_SRV: u32 = Self::COMPUTE_UAV + 4;
    const PIXEL_UAV: u32 = Self::PIXEL_SRV + 6;
    const CAPTURE_RECTS: u32 = Self::PIXEL_UAV + 2;
    const MATERIAL_SRV: u32 = Self::CAPTURE_RECTS + 2;
    const BLOCK_OUTPUT: u32 = Self::MATERIAL_SRV + 7;
    const COUNT: u32 = Self::BLOCK_OUTPUT + 3;

    /// Address one slot in the shared capture heap.
    fn slot(&self, index: u32) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        debug_assert!(index < Self::COUNT);
        D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: self.first.ptr + self.stride * index as usize,
        }
    }

    /// Create an SRV for a validated upload range or a full texture.
    fn read(
        &self,
        index: u32,
        resource: &ID3D12Resource,
        desc: Option<&D3D12_SHADER_RESOURCE_VIEW_DESC>,
    ) {
        let slot = self.slot(index);
        #[allow(unsafe_code)]
        // SAFETY: All resources outlive the heap and each optional descriptor is valid for this call.
        unsafe {
            self.device
                .CreateShaderResourceView(resource, desc.map(std::ptr::from_ref), slot);
        }
    }

    /// Bind a typed texture or shadow buffer without a counter resource.
    fn write(
        &self,
        index: u32,
        resource: &ID3D12Resource,
        desc: Option<&D3D12_UNORDERED_ACCESS_VIEW_DESC>,
    ) {
        let slot = self.slot(index);
        #[allow(unsafe_code)]
        // SAFETY: Every output is UAV capable and the shadow buffer has a typed descriptor.
        unsafe {
            self.device.CreateUnorderedAccessView(
                resource,
                None,
                desc.map(std::ptr::from_ref),
                slot,
            );
        }
    }

    /// Bind the immutable source mappings and the compact capture work lists.
    fn addresses(&self, upload: &FCardHistoryUpload, count: u32) -> Result<(), String> {
        let first = Self::COMPUTE_SRV;
        let views = [
            (0, upload.cards, DXGI_FORMAT_UNKNOWN, 16),
            (1, upload.table, DXGI_FORMAT_R32_TYPELESS, 4),
            (7, upload.pages, DXGI_FORMAT_R32G32B32A32_UINT, 16),
            (8, upload.tiles, DXGI_FORMAT_R32_UINT, 4),
        ];
        for (register, range, format, stride) in views {
            let desc = range
                .view(format, stride)
                .map_err(|e| format!("Describe history t{register}: {e}"))?;
            self.read(first + register, &upload.buffer, Some(&desc));
        }
        let bytes = count
            .checked_mul(16)
            .ok_or("Capture rectangle offset overflow")?;
        let range = FCardHistoryRange {
            offset: u64::from(bytes),
            bytes,
        };
        let desc = range
            .view(DXGI_FORMAT_R32G32B32A32_UINT, 16)
            .map_err(|e| format!("Describe capture coordinates: {e}"))?;
        self.read(first + 6, &upload.buffer, Some(&desc));
        Ok(())
    }
    /// Publish one writable uint4 per BC block without changing the sampled material format.
    fn block_outputs(&self, physical: &FSurfaceCacheAtlas) {
        let view = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: DXGI_FORMAT_R32G32B32A32_UINT,
            ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_UAV::default(),
            },
        };
        for (index, layer) in physical.images[1..4].iter().enumerate() {
            self.write(Self::BLOCK_OUTPUT + index as u32, layer, Some(&view));
        }
    }

    /// Bind the temporary page bounds as both vertex input and destination.
    fn capture_rectangles(&self, upload: &FCardHistoryUpload, count: u32) -> Result<(), String> {
        let bytes = count
            .checked_mul(16)
            .ok_or("Material rectangle range overflow")?;
        let rects = FCardHistoryRange {
            offset: u64::from(bytes),
            bytes,
        };
        let rect_view = rects
            .view(DXGI_FORMAT_R32G32B32A32_UINT, 16)
            .map_err(|e| format!("Describe material capture bounds: {e}"))?;
        for index in 0..2 {
            self.read(
                Self::CAPTURE_RECTS + index,
                &upload.buffer,
                Some(&rect_view),
            );
        }
        Ok(())
    }

    /// Bind the previous frame only when a shared card has a valid source.
    fn material_sources(
        &self,
        physical: &FSurfaceCacheAtlas,
        upload: &FCardHistoryUpload,
    ) -> Result<(), String> {
        let first = Self::MATERIAL_SRV;
        for (index, range, format, stride) in [
            (0, upload.cards, DXGI_FORMAT_UNKNOWN, 16),
            (1, upload.table, DXGI_FORMAT_R32_TYPELESS, 4),
            (6, upload.pages, DXGI_FORMAT_R32G32B32A32_UINT, 16),
        ] {
            let view = range
                .view(format, stride)
                .map_err(|e| format!("Describe material history t{index}: {e}"))?;
            self.read(first + index, &upload.buffer, Some(&view));
        }
        for (slot, layer) in (2..6).zip(&physical.images) {
            self.read(first + slot, layer, None);
        }
        Ok(())
    }

    /// Keep physical source views and transient outputs disjoint during reprojection.
    fn resample(&self, physical: &FSurfaceCacheAtlas, lighting: &FCardCaptureLightingAtlas) {
        let read = Self::COMPUTE_SRV;
        self.read(read + 2, &physical.images[4], None);
        self.read(read + 3, &physical.images[6], None);
        self.read(read + 4, &physical.images[7], None);
        self.read(
            read + 5,
            &physical.shadow.buffer,
            Some(&physical.shadow.read_view()),
        );
        let write = Self::COMPUTE_UAV;
        self.write(write, &lighting.direct, None);
        self.write(write + 1, &lighting.indirect, None);
        self.write(write + 2, &lighting.frames, None);
        self.write(
            write + 3,
            &lighting.shadow.buffer,
            Some(&lighting.shadow.write_view()),
        );
    }

    /// Combine new materials with resampled radiance and publish per-tile metadata.
    fn publish(&self, physical: &FSurfaceCacheAtlas, capture: &FCardCaptureAtlas) {
        let lighting = &capture.lighting;
        let read = Self::PIXEL_SRV;
        self.read(read, &capture.images[0], None);
        self.read(read + 1, &capture.images[2], None);
        self.read(read + 2, &lighting.direct, None);
        self.read(read + 3, &lighting.indirect, None);
        self.read(read + 4, &lighting.frames, None);
        self.read(
            read + 5,
            &lighting.shadow.buffer,
            Some(&lighting.shadow.read_view()),
        );
        let write = Self::PIXEL_UAV;
        self.write(write, &physical.images[7], None);
        self.write(
            write + 1,
            &physical.shadow.buffer,
            Some(&physical.shadow.write_view()),
        );
    }
}

impl FCardCopyBindings {
    /// Capture the same upload ranges bound to the resampling shader, including previous mip data.
    pub(super) fn dump_upload(&self, dump: &mut dump_gpu::FDump) -> Result<(), String> {
        if !dump.active() {
            return Ok(());
        }
        dump.begin("LumenScene/UploadCardCaptureData", &[]);
        dump.end();
        let bytes = self
            .count
            .checked_mul(16)
            .ok_or("Capture rectangle byte count overflow")?;
        for (name, offset) in [
            ("Lumen.CardPhysicalRects", 0),
            ("Lumen.CardCaptureRects", u64::from(bytes)),
        ] {
            dump.upload_range(name, &self.upload.buffer, "StructuredUint4", offset, bytes)
                .map_err(|e| format!("Record rectangle range {name}: {e}"))?;
        }
        let upload = &self.upload;
        if self.reads_history || self.material_copy_count > 0 {
            for (name, format, range) in [
                ("Lumen.PreviousCardData", "StructuredFloat4", upload.cards),
                ("Lumen.PreviousPageTable", "ByteAddressBuffer", upload.table),
            ] {
                dump.upload_range(name, &upload.buffer, format, range.offset, range.bytes)
                    .map_err(|e| format!("Record old lookup {name}: {e}"))?;
            }
        }
        for (name, format, range) in [
            (
                "Lumen.CardPageResampleDataBuffer",
                "StructuredUint4",
                upload.pages,
            ),
            (
                "Lumen.CardTileResampleDataBuffer",
                "ByteAddressBuffer",
                upload.tiles,
            ),
        ] {
            dump.upload_range(name, &upload.buffer, format, range.offset, range.bytes)
                .map_err(|e| format!("Record resampling input {name}: {e}"))?;
        }
        Ok(())
    }

    /// Convert a table index to a GPU handle in the currently bound heap.
    fn table(&self, index: u32) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        debug_assert!(index < FCardHistoryDescriptors::COUNT);
        #[allow(unsafe_code)]
        // SAFETY: The shader-visible heap remains owned by the frame's copy bindings.
        let mut slot = unsafe { self.heap.GetGPUDescriptorHandleForHeapStart() };
        slot.ptr += self.stride * u64::from(index);
        slot
    }

    /// Draw every rectangle so invalid source records clear the ordinary raster pages.
    fn draw_materials(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &FCardCopyPipeline,
        capture: [u32; 2],
        physical: [u32; 2],
    ) {
        let [w, h] = capture.map(|n| (n as f32).recip());
        let vertex = [1., w, h, 0., w, h, 0.];
        let [width, height] = physical.map(|n| n as f32);
        let pixel = [width, height, width.recip(), height.recip(), 0.];
        let rects = self.table(FCardHistoryDescriptors::CAPTURE_RECTS);
        let materials = self.table(FCardHistoryDescriptors::MATERIAL_SRV);
        #[allow(unsafe_code)]
        // SAFETY: Both tables belong to the retained heap and the atlas owns the bound RTVs and DSV.
        unsafe {
            list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            list.SetGraphicsRootSignature(&pipeline.material_root);
            list.SetGraphicsRootDescriptorTable(0, rects);
            list.SetGraphicsRootDescriptorTable(1, materials);
            list.SetGraphicsRoot32BitConstants(2, 7, vertex.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(3, 5, pixel.as_ptr().cast(), 0);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.SetPipelineState(&pipeline.material_resample);
            list.DrawInstanced(6, self.count, 0, 0);
        }
    }

    /// Record one group per destination tile, including invalid pages that require zero history.
    fn dispatch_history(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &FCardCopyPipeline,
        constants: [u32; 5],
    ) {
        let input = self.table(FCardHistoryDescriptors::COMPUTE_SRV);
        let output = self.table(FCardHistoryDescriptors::COMPUTE_UAV);
        #[allow(unsafe_code)]
        // SAFETY: Work list lengths and the five constant words match the mounted compute stage.
        unsafe {
            list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            list.SetComputeRootSignature(&pipeline.resample_root);
            list.SetComputeRootDescriptorTable(0, input);
            list.SetComputeRootDescriptorTable(1, output);
            list.SetComputeRoot32BitConstants(2, 5, constants.as_ptr().cast(), 0);
            list.SetPipelineState(&pipeline.resample);
            list.Dispatch(self.upload.tiles.bytes / 4, 1, 1);
        }
    }

    /// Rebind both stages after switching from a single material output to three lighting targets.
    fn draw_history(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &FCardCopyPipeline,
        first: D3D12_CPU_DESCRIPTOR_HANDLE,
        vertex: [f32; 7],
        pixel: [u32; 4],
    ) {
        let rectangles = self.table(0);
        let input = self.table(FCardHistoryDescriptors::PIXEL_SRV);
        let output = self.table(FCardHistoryDescriptors::PIXEL_UAV);
        #[allow(unsafe_code)]
        // SAFETY: Three adjacent RTVs precede UAV registers three and four in the pixel stage.
        unsafe {
            list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            list.SetGraphicsRootSignature(&pipeline.publish_root);
            list.SetGraphicsRootDescriptorTable(0, rectangles);
            list.SetGraphicsRootDescriptorTable(1, input);
            list.SetGraphicsRoot32BitConstants(2, 7, vertex.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(3, 4, pixel.as_ptr().cast(), 0);
            list.SetGraphicsRootDescriptorTable(4, output);
            list.OMSetRenderTargets(3, Some(&first), true, None);
            list.SetPipelineState(&pipeline.publish);
            list.DrawInstanced(6, self.count, 0, 0);
            list.OMSetRenderTargets(0, None, false, None);
        }
    }
}

/// Direct and indirect light are resampled together before any old page can be recycled.
impl FSurfaceCacheAtlas {
    /// Preserve physical source pages until the temporary material pass has consumed them.
    pub(super) fn resample_materials(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &FCardCopyPipeline,
        capture: &FCardCaptureAtlas,
        bindings: &FCardCopyBindings,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        if bindings.material_copy_count == 0 {
            return Ok(());
        }
        capture
            .viewport(list, [[0, 0], capture.size])
            .map_err(|e| format!("Bind material reprojection viewport: {e}"))?;
        let render = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let read = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        let history = [
            "Lumen.PreviousSceneDepth",
            "Lumen.PreviousSceneAlbedo",
            "Lumen.PreviousSceneNormal",
            "Lumen.PreviousSceneEmissive",
        ];
        if dump.active() {
            dump.begin("LumenScene/ImportMaterialHistory", &[]);
            dump.end();
            for (index, name) in history.into_iter().enumerate() {
                self.dump_material(dump, pipeline, index, name)
                    .map_err(|e| format!("Read old material layer {name}: {e}"))?;
            }
        }
        dump.begin(
            "LumenScene/ResampleLumenCards",
            &[
                "Lumen.CardCaptureRects",
                "Lumen.CardPageResampleDataBuffer",
                "Lumen.PreviousCardData",
                "Lumen.PreviousPageTable",
                history[0],
                history[1],
                history[2],
                history[3],
            ],
        );
        for image in &self.images[..if self.is_compressed() { 1 } else { 4 }] {
            FD3D12DynamicRHI::transition(list, image, render, read);
        }
        bindings.draw_materials(list, pipeline, capture.size, self.size);
        for image in &self.images[..if self.is_compressed() { 1 } else { 4 }] {
            FD3D12DynamicRHI::transition(list, image, read, render);
        }
        dump.end();
        if dump.active() {
            for (name, image) in [
                "Lumen.ResampledMaterialAlbedo",
                "Lumen.ResampledMaterialNormal",
                "Lumen.ResampledMaterialEmissive",
            ]
            .into_iter()
            .zip(&capture.images)
            {
                dump.texture(name, image, render)
                    .map_err(|e| format!("Capture reprojected layer {name}: {e}"))?;
            }
            dump.texture(
                "Lumen.ResampledMaterialDepth",
                &capture.depth.resource,
                D3D12_RESOURCE_STATE_DEPTH_WRITE,
            )
            .map_err(|e| format!("Capture reprojected depth: {e}"))?;
        }
        Ok(())
    }

    /// Move the old physical lighting and per-tile metadata into compute-readable states.
    fn history_read(&self, list: &ID3D12GraphicsCommandList, begin: bool) {
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let change = |image: &ID3D12Resource, write| {
            let (before, after) = if begin { (write, read) } else { (read, write) };
            FD3D12DynamicRHI::transition(list, image, before, after);
        };
        for index in [4, 6, 7] {
            change(&self.images[index], D3D12_RESOURCE_STATE_RENDER_TARGET);
        }
        change(&self.shadow.buffer, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
    }

    /// Snapshot only valid previous-frame inputs, before any material or lighting writes.
    fn begin_history(&self, dump: &mut dump_gpu::FDump, reads_history: bool) -> Result<(), String> {
        if !dump.active() {
            return Ok(());
        }
        let mut inputs = vec![
            "Lumen.CardCaptureRects",
            "Lumen.CardPageResampleDataBuffer",
            "Lumen.CardTileResampleDataBuffer",
        ];
        if reads_history {
            let history = [
                ("Lumen.PreviousDirectLightingAtlas", 4),
                ("Lumen.PreviousIndirectLightingAtlas", 6),
                ("Lumen.PreviousRadiosityNumFramesAccumulatedAtlas", 7),
            ];
            let shadow = "Lumen.PreviousTileShadowDownsampleFactorAtlas";
            dump.begin("LumenScene/ImportLightingHistory", &[]);
            dump.end();
            for (name, index) in history {
                dump.texture(
                    name,
                    &self.images[index],
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                )
                .map_err(|e| format!("Read previous lighting {name}: {e}"))?;
                inputs.push(name);
            }
            self.shadow
                .dump(dump, shadow)
                .map_err(|e| format!("Read previous shadow factors: {e}"))?;
            inputs.extend(["Lumen.PreviousCardData", "Lumen.PreviousPageTable", shadow]);
        }
        dump.begin(
            "LumenScene/ResampleLightingHistoryToCardCaptureAtlas",
            &inputs,
        );
        Ok(())
    }

    /// Reproject the previous high resolution mip onto new capture rectangles.
    pub(super) fn resample_history(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &FCardCopyPipeline,
        source: &FCardCaptureAtlas,
        bindings: &FCardCopyBindings,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let [width, height] = self.size.map(|v| v as f32);
        let constants = [
            width.to_bits(),
            height.to_bits(),
            width.recip().to_bits(),
            height.recip().to_bits(),
            source.size[0] / 8,
        ];
        let render = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let lighting = &source.lighting;
        self.begin_history(dump, bindings.reads_history)
            .map_err(|e| format!("Capture previous surface lighting: {e}"))?;
        self.history_read(list, true);
        lighting.transition(list, render, write);
        bindings.dispatch_history(list, pipeline, constants);
        self.history_read(list, false);
        dump.end();
        lighting
            .dump(dump)
            .map_err(|e| format!("Capture resampled lighting: {e}"))?;
        lighting.transition(list, write, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        FD3D12DynamicRHI::transition(
            list,
            &lighting.shadow.buffer,
            write,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
        Ok(())
    }

    /// Transfer the resampled pages after their original physical allocations are no longer needed.
    pub(super) fn publish_history(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &FCardCopyPipeline,
        source: &FCardCaptureAtlas,
        bindings: &FCardCopyBindings,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let render = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let read = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let pixel = [
            source.size[0] / 8,
            source.size[1] / 8,
            self.size[0] / 8,
            bindings.diffuse_color_boost.to_bits(),
        ];
        dump.begin(
            "LumenScene/CopyCardCaptureLightingToAtlas",
            &[
                "Lumen.CardCaptureAlbedoAtlas",
                "Lumen.CardCaptureEmissiveAtlas",
                "Lumen.CardPhysicalRects",
                "Lumen.CardCaptureRects",
                "Lumen.ResampledCardCaptureDirectLighting",
                "Lumen.ResampledCardCaptureIndirectLighting",
                "Lumen.ResampledCardCaptureNumFramesAccumulated",
                "Lumen.ResampledCardCaptureTileShadowDownsampleFactorAtlas",
            ],
        );
        #[allow(unsafe_code)]
        // SAFETY: The persistent RTV heap stores direct, final and indirect layers starting at slot four.
        let mut first = unsafe { self.rtv.GetCPUDescriptorHandleForHeapStart() };
        first.ptr += 4 * self.stride;
        FD3D12DynamicRHI::transition(list, &self.images[7], render, write);
        if self.is_compressed() {
            FCardCopyPipeline::set_viewport(list, self.size);
        }
        bindings.draw_history(
            list,
            pipeline,
            first,
            self.rectangle_constants(source),
            pixel,
        );
        FD3D12DynamicRHI::transition(list, &self.images[7], write, render);
        source.lighting.transition(list, read, render);
        FD3D12DynamicRHI::transition(list, &source.lighting.shadow.buffer, read, write);
        source.transition(list, false);
        dump.end();
        self.dump_history(dump)
            .map_err(|e| format!("Capture published lighting history: {e}"))
    }

    /// Keep the raster UV transform identical for material layers and lighting history.
    fn rectangle_constants(&self, source: &FCardCaptureAtlas) -> [f32; 7] {
        let [w, h] = self.size;
        let [u, v] = source.size;
        [
            1.,
            1. / w as f32,
            1. / h as f32,
            0.,
            1. / u as f32,
            1. / v as f32,
            0.,
        ]
    }

    /// Expose the publication boundary before card lighting overwrites the scheduled tiles.
    fn dump_history(&self, dump: &mut dump_gpu::FDump) -> Result<(), String> {
        for (name, index) in [
            ("Lumen.CardCapture.DirectLightingAtlas", 4),
            ("Lumen.CardCapture.FinalLightingAtlas", 5),
            ("Lumen.CardCapture.IndirectLightingAtlas", 6),
            ("Lumen.CardCapture.RadiosityNumFramesAccumulatedAtlas", 7),
        ] {
            dump.texture(
                name,
                &self.images[index],
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            )
            .map_err(|e| format!("Read back {name}: {e}"))?;
        }
        self.shadow
            .dump(dump, "Lumen.TileShadowDownsampleFactorAtlas")
            .map_err(|e| format!("Read physical tile factors: {e}"))
    }
}

impl FCardTileShadowAtlas {
    /// Export typed masks as the original eight dwords per tile.
    fn dump(&self, dump: &mut dump_gpu::FDump, name: &str) -> Result<(), String> {
        dump.buffer(name, &self.buffer, "PF_R32_UINT", [self.vectors * 4, 1])
            .map_err(|e| format!("Capture {name}: {e}"))
    }
}

impl FCardCaptureLightingAtlas {
    /// Read back temporary lighting before the raster stage consumes the UAV contents.
    fn dump(&self, dump: &mut dump_gpu::FDump) -> Result<(), String> {
        for (name, image) in [
            ("Lumen.ResampledCardCaptureDirectLighting", &self.direct),
            ("Lumen.ResampledCardCaptureIndirectLighting", &self.indirect),
            (
                "Lumen.ResampledCardCaptureNumFramesAccumulated",
                &self.frames,
            ),
        ] {
            dump.texture(name, image, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)
                .map_err(|e| format!("Capture {name}: {e}"))?;
        }
        self.shadow
            .dump(
                dump,
                "Lumen.ResampledCardCaptureTileShadowDownsampleFactorAtlas",
            )
            .map_err(|e| format!("Read capture tile factors: {e}"))
    }
}

impl FCardCaptureAtlas {
    /// Move capture outputs between render and pixel sampling states.
    fn transition(&self, list: &ID3D12GraphicsCommandList, read: bool) {
        let change = |image: &ID3D12Resource, write| {
            let pixel = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
            let (before, after) = if read { (write, pixel) } else { (pixel, write) };
            FD3D12DynamicRHI::transition(list, image, before, after);
        };
        for image in &self.images {
            change(image, D3D12_RESOURCE_STATE_RENDER_TARGET);
        }
        change(&self.depth.resource, D3D12_RESOURCE_STATE_DEPTH_WRITE);
    }
}
