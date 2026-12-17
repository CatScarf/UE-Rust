use super::*;

/// Identify which cached single-image post-process texture slot is being updated or read.
#[derive(Clone, Copy)]
pub(super) enum EPostProcessTextureSlot {
    GradingLut,
    BloomDirtMask,
    LensFlareBokeh,
}

/// A device-local four-byte texture kept shader-readable between command submissions.
pub struct FD3D12Texture {
    pub(super) resource: ID3D12Resource,
    pub(super) owner: ID3D12Device,
    pub(super) desc: FRHITextureDesc,
    pub(super) copy_format: DXGI_FORMAT,
}

pub(super) struct FAtmosphereLut {
    pub image: FD3D12Texture,
    pub ready: bool,
    pub name: &'static str,
    source: std::sync::Arc<Vec<[f32; 3]>>,
}

impl FAtmosphereLut {
    pub const NAMES: [&'static str; 2] = [
        "SkyAtmosphere.TransmittanceLut",
        "SkyAtmosphere.MultiScatteredLuminanceLut",
    ];
    const EXTENTS: [[u32; 2]; 2] = [[256, 64], [32, 32]];

    /// Execute one optical table producer and expose it for filtered sampling.
    pub(super) fn integrate(
        &self,
        list: &ID3D12GraphicsCommandList,
        pipeline: &ID3D12PipelineState,
    ) {
        let [width, height] = self.image.desc.extent;
        FD3D12DynamicRHI::transition(
            list,
            &self.image.resource,
            D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        #[allow(unsafe_code)]
        // SAFETY: The matching typed UAV and dimensions are bound for this retained texture.
        unsafe {
            list.SetPipelineState(pipeline);
            list.Dispatch(width.div_ceil(8), height.div_ceil(8), 1);
        }
        FD3D12DynamicRHI::transition(
            list,
            &self.image.resource,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
        );
    }

    /// Record extinction before multiple scattering and capture the actual GPU texture contents.
    pub(super) fn record(
        list: &ID3D12GraphicsCommandList,
        tables: &[Option<Self>; 2],
        pipelines: &[ID3D12PipelineState; 2],
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let [Some(transmission), Some(multiple)] = tables else {
            return Err("Missing atmosphere lookup pair".into());
        };
        let rebuild = !transmission.ready || !multiple.ready;
        for (i, table) in [transmission, multiple].into_iter().enumerate() {
            if rebuild {
                let inputs = ["Scene", Self::NAMES[0]];
                let event = if i == 0 {
                    "Scene/SkyAtmosphere/RenderTransmittanceLut"
                } else {
                    "Scene/SkyAtmosphere/RenderMultiScatteredLuminanceLut"
                };
                dump.begin(event, &inputs[..=i]);
                table.integrate(list, &pipelines[i]);
                dump.end();
            } else if dump.active() {
                dump.begin(&format!("Scene/SkyAtmosphere/Reuse/{}", table.name), &[]);
                dump.end();
            }
            dump.texture(
                table.name,
                &table.image.resource,
                D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
            )
            .map_err(|e| format!("Read back {}: {e}", table.name))?;
        }
        Ok(())
    }

    /// Identify immutable scattering tables shared across frames and cube faces.
    fn matches(&self, input: &rhi::FRHIExternalImage) -> bool {
        self.image.desc.extent == input.extent
            && std::sync::Arc::ptr_eq(&self.source, &input.texels)
    }
}

impl FD3D12Texture {
    /// Return the immutable storage descriptor.
    pub fn desc(&self) -> FRHITextureDesc {
        self.desc
    }

    /// Reject cross-device bindings before recording GPU commands.
    pub(super) fn check_owner(&self, device: &ID3D12Device) -> Result<(), String> {
        if self.owner != *device {
            return Err("Texture belongs to another D3D12 device".into());
        }
        Ok(())
    }

    /// Transition only the mip selected by the view.
    pub(super) fn barrier(
        &self,
        list: &ID3D12GraphicsCommandList,
        mip: u16,
        from: D3D12_RESOURCE_STATES,
        to: D3D12_RESOURCE_STATES,
    ) {
        FD3D12DynamicRHI::transition_subresource(list, &self.resource, u32::from(mip), from, to);
    }
}

impl FD3D12DynamicRHI {
    /// Retain immutable optical textures until the scene changes atmosphere.
    pub(super) fn prepare_atmosphere_luts(
        &mut self,
        images: &[rhi::FRHIExternalImage],
    ) -> Result<(), String> {
        let inputs =
            FAtmosphereLut::NAMES.map(|name| images.iter().find(|image| image.name == name));
        match inputs {
            [None, None] => {
                self.atmosphere_luts = [None, None];
                return Ok(());
            }
            [Some(_), Some(_)] => {}
            _ => return Err("Incomplete optical lookup pair".into()),
        }
        for (index, source) in inputs.into_iter().flatten().enumerate() {
            if source.extent != FAtmosphereLut::EXTENTS[index] {
                return Err(format!(
                    "Unexpected {} extent {:?}",
                    source.name, source.extent
                ));
            }
            if self.atmosphere_luts[index]
                .as_ref()
                .is_some_and(|cached| cached.matches(source))
            {
                continue;
            }
            let image = self
                .allocate_atmosphere_lut(source)
                .map_err(|e| format!("Create {}: {e}", source.name))?;
            self.atmosphere_luts[index] = Some(FAtmosphereLut {
                image,
                ready: false,
                name: source.name,
                source: source.texels.clone(),
            });
        }
        Ok(())
    }

    /// Reserve a packed optical target for the native shader producer.
    fn allocate_atmosphere_lut(
        &self,
        source: &rhi::FRHIExternalImage,
    ) -> Result<FD3D12Texture, String> {
        let extent = source.extent;
        let [w, h] = extent;
        let count = u64::from(w) * u64::from(h);
        if count == 0 || count != source.texels.len() as u64 {
            return Err(format!(
                "Expected {w}x{h} optical texels, got {}",
                source.texels.len()
            ));
        }
        self.allocate_texture_2d(
            FRHITextureDesc {
                extent,
                num_mips: 1,
            },
            DXGI_FORMAT_R11G11B10_FLOAT,
            1,
        )
        .map_err(|e| format!("Allocate optical texture: {e}"))
    }

    /// Create a castable BC texture in COMMON for use with legacy transition barriers.
    pub(super) fn surface_uav_texture(
        device: &ID3D12Device,
        extent: [u32; 2],
        format: DXGI_FORMAT,
    ) -> Result<ID3D12Resource, String> {
        let alias = DXGI_FORMAT_R32G32B32A32_UINT;
        let formats: &[DXGI_FORMAT] = match format {
            DXGI_FORMAT_BC7_UNORM => &[DXGI_FORMAT_BC7_UNORM_SRGB, format, alias],
            DXGI_FORMAT_BC5_UNORM | DXGI_FORMAT_BC6H_UF16 => &[format, alias],
            _ => return Err(format!("Unsupported block UAV format {format:?}")),
        };
        if extent
            .iter()
            .any(|&size| size == 0 || size > 16384 || !size.is_multiple_of(4))
        {
            return Err(format!("Invalid castable surface extent {extent:?}"));
        }
        let device = device
            .cast::<ID3D12Device12>()
            .map_err(|e| format!("Open castable resource interface: {e}"))?;
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC1 {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(extent[0]),
            Height: extent[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut resource = None;
        #[allow(unsafe_code)]
        // SAFETY: Each view is compatible with one 128-bit block and the slice lives through creation.
        unsafe {
            device.CreateCommittedResource3(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_BARRIER_LAYOUT_COMMON,
                None,
                None,
                Some(formats),
                &mut resource,
            )
        }
        .map_err(|e| format!("Allocate castable {format:?} surface at {extent:?}: {e}"))?;
        resource.ok_or_else(|| format!("Missing castable surface {format:?}"))
    }

    /// Allocate a single-mip sampled texture or typed staging UAV in its first use state.
    pub(super) fn surface_texture(
        device: &ID3D12Device,
        extent: [u32; 2],
        format: DXGI_FORMAT,
        writable: bool,
    ) -> Result<ID3D12Resource, String> {
        if extent.iter().any(|&n| n == 0 || n > 16384) {
            return Err(format!("Invalid surface texture extent {extent:?}"));
        }
        let (flags, state) = if writable {
            (
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )
        } else {
            (
                D3D12_RESOURCE_FLAG_NONE,
                D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
            )
        };
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(extent[0]),
            Height: extent[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: flags,
            ..Default::default()
        };
        let mut resource = None;
        #[allow(unsafe_code)]
        // SAFETY: The descriptors are live for creation and the initial state matches the UAV flag.
        unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                state,
                None,
                &mut resource,
            )
        }
        .map_err(|e| format!("Create surface texture {format:?} at {extent:?}: {e}"))?;
        resource.ok_or_else(|| format!("No resource for {format:?} at {extent:?}"))
    }

    /// Reserve typeless storage for color views and typed storage for UAV operations.
    fn allocate_texture_2d(
        &self,
        desc: FRHITextureDesc,
        format: DXGI_FORMAT,
        slices: u16,
    ) -> Result<FD3D12Texture, String> {
        desc.validate()
            .map_err(|e| format!("Texture allocation: {e}"))?;
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let descriptor = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(desc.extent[0]),
            Height: desc.extent[1],
            DepthOrArraySize: slices,
            MipLevels: desc.num_mips,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: if !matches!(
                format,
                DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R11G11B10_FLOAT | DXGI_FORMAT_R16_UINT
            ) {
                D3D12_RESOURCE_FLAG_NONE
            } else {
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
            },
            ..Default::default()
        };
        let mut resource = None;
        #[allow(unsafe_code)]
        // SAFETY: Validated dimensions and heap descriptors remain live through allocation.
        unsafe {
            self.device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &descriptor,
                D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                None,
                &mut resource,
            )
        }
        .map_err(|e| format!("Create texture {desc:?} in {format:?}: {e}"))?;
        Ok(FD3D12Texture {
            owner: self.device.clone(),
            copy_format: if format == DXGI_FORMAT_R8G8B8A8_TYPELESS {
                DXGI_FORMAT_R8G8B8A8_UNORM
            } else {
                format
            },
            desc,
            resource: resource.ok_or("Missing texture resource")?,
        })
    }

    /// Create a typed single-level atlas in its normal sampleable state.
    pub(super) fn create_probe_atlas(
        &self,
        extent: [u32; 2],
        format: DXGI_FORMAT,
    ) -> Result<FD3D12Texture, String> {
        let desc = FRHITextureDesc {
            extent,
            num_mips: 1,
        };
        self.allocate_texture_2d(desc, format, 1)
            .map_err(|e| format!("Create probe atlas {extent:?}: {e}"))
    }

    /// Allocate a writable cubemap with a complete mip chain in shader-readable state.
    pub(super) fn create_sky_cube(&self, side: u32) -> Result<FD3D12Texture, String> {
        let levels = side.checked_ilog2().ok_or("Empty sky cubemap")? + 1;
        let desc = FRHITextureDesc {
            extent: [side; 2],
            num_mips: levels as u16,
        };
        self.allocate_texture_2d(desc, DXGI_FORMAT_R11G11B10_FLOAT, 6)
            .map_err(|e| format!("Create {side}-pixel reflection capture: {e}"))
    }

    /// Upload six face-major mip chains to a single cube-compatible default heap resource.
    pub(super) fn create_texture_cube(
        &mut self,
        source: &rhi::FRHIMeshTexture,
    ) -> Result<FD3D12Texture, String> {
        let [width, height] = source.extent;
        if width != height || !source.levels.len().is_multiple_of(6) {
            return Err(format!(
                "Invalid cube layout {width}x{height} with {} subresources",
                source.levels.len()
            ));
        }
        let num_mips =
            u16::try_from(source.levels.len() / 6).map_err(|e| format!("Cube mip count: {e}"))?;
        let desc = FRHITextureDesc {
            extent: source.extent,
            num_mips,
        };
        desc.validate()
            .map_err(|e| format!("Cube descriptor: {e}"))?;
        let mut updates = Vec::with_capacity(source.levels.len());
        for (index, data) in source.levels.iter().enumerate() {
            let mip = (index % usize::from(num_mips)) as u16;
            let size = desc
                .mip_extent(mip)
                .map_err(|e| format!("Cube mip {mip}: {e}"))?;
            updates.push(FUpdateTextureRegion2D::packed(mip, size, data));
        }
        let mut image = self
            .allocate_texture_2d(desc, DXGI_FORMAT_R8G8B8A8_UNORM, 6)
            .map_err(|e| format!("Allocate cube: {e}"))?;
        self.upload_texture_subresources(&mut image, &updates, true)
            .map_err(|e| format!("Upload cube: {e}"))?;
        Ok(image)
    }

    /// Initialize every mip in one upload before exposing a texture to shader reads.
    pub fn create_texture_2d(
        &mut self,
        extent: [u32; 2],
        mips: &[&[u8]],
    ) -> Result<FD3D12Texture, String> {
        self.create_sampled_texture(extent, mips, false)
            .map_err(|e| format!("Create typed texture: {e}"))
    }

    /// Upload the immutable, filterable two-channel split-sum BRDF once on this device.
    pub(super) fn prepare_environment_brdf(
        &mut self,
        table: &rhi::FPreintegratedGF,
    ) -> Result<(), String> {
        if self.preintegrated_gf.is_some() {
            return Ok(());
        }
        let extent = rhi::FPreintegratedGF::EXTENT;
        let desc = FRHITextureDesc {
            extent,
            num_mips: 1,
        };
        let mut texture = self
            .allocate_texture_2d(desc, DXGI_FORMAT_R16G16_UNORM, 1)
            .map_err(|e| format!("Allocate PreintegratedGF: {e}"))?;
        let data = FUpdateTextureRegion2D::packed(0, extent, table.texels.as_flattened());
        self.update_texture_2d(&mut texture, &[data])
            .map_err(|e| format!("Upload PreintegratedGF: {e}"))?;
        self.preintegrated_gf = Some(texture);
        Ok(())
    }

    /// Upload an immutable RGBA16F lookup table once on this device.
    pub(super) fn prepare_half_float_lut(
        &mut self,
        matrix: bool,
        lut: &rhi::FHalfFloatLut,
    ) -> Result<(), String> {
        let ready = if matrix {
            self.ggx_ltc_mat.is_some()
        } else {
            self.ggx_ltc_amp.is_some()
        };
        if ready {
            return Ok(());
        }
        let desc = FRHITextureDesc {
            extent: lut.extent,
            num_mips: 1,
        };
        let mut texture = self
            .allocate_texture_2d(desc, DXGI_FORMAT_R16G16B16A16_FLOAT, 1)
            .map_err(|e| format!("Allocate LTC LUT: {e}"))?;
        self.upload_half_float_slices(&mut texture, lut.extent, &[&lut.texels])
            .map_err(|e| format!("Upload LTC LUT: {e}"))?;
        if matrix {
            self.ggx_ltc_mat = Some(texture);
        } else {
            self.ggx_ltc_amp = Some(texture);
        }
        Ok(())
    }

    /// Upload the active IES profile array when the content digest changes.
    pub(super) fn prepare_ies_atlas(
        &mut self,
        atlas: &rhi::FIESProfileAtlas,
    ) -> Result<(), String> {
        if self.ies_atlas.as_ref().is_some_and(|a| a.0 == atlas.digest) {
            return Ok(());
        }
        let slices =
            u16::try_from(atlas.slices.len()).map_err(|e| format!("IES atlas slice count: {e}"))?;
        let desc = FRHITextureDesc {
            extent: atlas.extent,
            num_mips: 1,
        };
        let mut texture = self
            .allocate_texture_2d(desc, DXGI_FORMAT_R16G16B16A16_FLOAT, slices)
            .map_err(|e| format!("Allocate IES atlas: {e}"))?;
        let refs: Vec<&[[u16; 4]]> = atlas.slices.iter().map(Box::as_ref).collect();
        self.upload_half_float_slices(&mut texture, atlas.extent, &refs)
            .map_err(|e| format!("Upload IES atlas: {e}"))?;
        self.ies_atlas = Some((atlas.digest, texture, u32::from(slices)));
        Ok(())
    }

    /// Allocate and upload a full six-face RGBA16F cubemap mip chain for ambient post-processing.
    pub(super) fn create_half_float_cube(
        &mut self,
        size: u32,
        mips: &[Vec<u8>],
    ) -> Result<FD3D12Texture, String> {
        if size == 0 || mips.is_empty() || !mips.len().is_multiple_of(6) {
            return Err(format!(
                "Invalid half-float cube {size} with {} slices",
                mips.len()
            ));
        }
        let num_mips =
            u16::try_from(mips.len() / 6).map_err(|e| format!("Half-float cube mips: {e}"))?;
        let desc = FRHITextureDesc {
            extent: [size, size],
            num_mips,
        };
        let mut texture = self
            .allocate_texture_2d(desc, DXGI_FORMAT_R16G16B16A16_FLOAT, 6)
            .map_err(|e| format!("Allocate half-float cube: {e}"))?;
        self.upload_half_float_cube(&mut texture, size, mips)
            .map_err(|e| format!("Upload half-float cube: {e}"))?;
        Ok(texture)
    }

    /// Cache up to four active ambient cubemaps keyed by content digest.
    pub(super) fn prepare_ambient_cubemaps(
        &mut self,
        cubes: &[rhi::FRHIPostProcessCube<'_>],
    ) -> Result<(), String> {
        for cube in cubes.iter().take(4) {
            if self.ambient_cubemaps.iter().any(|(d, _)| *d == cube.digest) {
                continue;
            }
            let texture = self.create_half_float_cube(cube.size, cube.mips)?;
            self.ambient_cubemaps.push((cube.digest, texture));
        }
        if self.ambient_cubemaps.len() > 16 {
            let active: Vec<u64> = cubes.iter().map(|c| c.digest).collect();
            self.ambient_cubemaps.retain(|(d, _)| active.contains(d));
        }
        Ok(())
    }

    /// Upload an immutable post-process LUT, dirt mask, or lens flare bokeh texture when its digest changes.
    pub(super) fn prepare_post_process_texture(
        &mut self,
        slot: EPostProcessTextureSlot,
        source: Option<rhi::FRHIPostProcessTexture<'_>>,
    ) -> Result<(), String> {
        let Some(tex) = source else {
            return Ok(());
        };
        let cached = match slot {
            EPostProcessTextureSlot::GradingLut => &self.color_grading_lut,
            EPostProcessTextureSlot::BloomDirtMask => &self.bloom_dirt_mask,
            EPostProcessTextureSlot::LensFlareBokeh => &self.lens_flare_bokeh,
        };
        if cached
            .as_ref()
            .is_some_and(|(digest, _, srgb)| *digest == tex.digest && *srgb == tex.srgb)
        {
            return Ok(());
        }
        let texture = self
            .create_sampled_texture(tex.extent, &[tex.rgba], true)
            .map_err(|e| format!("Upload post process texture: {e}"))?;
        let entry = Some((tex.digest, texture, tex.srgb));
        match slot {
            EPostProcessTextureSlot::GradingLut => self.color_grading_lut = entry,
            EPostProcessTextureSlot::BloomDirtMask => self.bloom_dirt_mask = entry,
            EPostProcessTextureSlot::LensFlareBokeh => self.lens_flare_bokeh = entry,
        }
        Ok(())
    }

    /// Lazily create a 1x1 white texture used when lens flares run without an authored bokeh shape.
    pub(super) fn prepare_white_bokeh(&mut self) -> Result<&FD3D12Texture, String> {
        if self.bokeh_fallback.is_none() {
            let texture = self
                .create_sampled_texture([1, 1], &[&[255, 255, 255, 255]], true)
                .map_err(|e| format!("Create white bokeh fallback: {e}"))?;
            self.bokeh_fallback = Some(texture);
        }
        self.bokeh_fallback
            .as_ref()
            .ok_or_else(|| "Missing white bokeh fallback".into())
    }

    /// Upload linear RGBA8 data for either typed storage or a later sRGB shader view.
    pub(super) fn create_sampled_texture(
        &mut self,
        extent: [u32; 2],
        mips: &[&[u8]],
        typeless: bool,
    ) -> Result<FD3D12Texture, String> {
        let desc = FRHITextureDesc {
            extent,
            num_mips: u16::try_from(mips.len()).map_err(|e| format!("Invalid mip count: {e}"))?,
        };
        desc.validate()
            .map_err(|e| format!("Texture creation: {e}"))?;
        let mut regions = Vec::with_capacity(mips.len());
        for (i, bytes) in mips.iter().enumerate() {
            let size = desc
                .mip_extent(i as u16)
                .map_err(|e| format!("Initial mip {i}: {e}"))?;
            let region = FUpdateTextureRegion2D::packed(i as u16, size, bytes);
            region
                .validate(desc)
                .map_err(|e| format!("Initial data mip {i}: {e}"))?;
            regions.push(region);
        }
        let mut texture = self
            .allocate_texture_2d(
                desc,
                if typeless {
                    DXGI_FORMAT_R8G8B8A8_TYPELESS
                } else {
                    DXGI_FORMAT_R8G8B8A8_UNORM
                },
                1,
            )
            .map_err(|e| format!("Allocate texture chain: {e}"))?;
        self.update_texture_2d(&mut texture, &regions)
            .map_err(|e| format!("Initialize texture: {e}"))?;
        Ok(texture)
    }
}

pub(super) enum Presentation {
    Window(IDXGISwapChain3),
    Offscreen(ID3D12Resource),
}

impl Presentation {
    /// Allocate a BGRA render target with the same format and initial state as the flip chain.
    pub fn offscreen(device: &ID3D12Device, (w, h): (u32, u32)) -> Result<Self, String> {
        if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
            return Err(format!("Invalid render target {w}x{h}"));
        }
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: w.into(),
            Height: h,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let mut image = None;
        #[allow(unsafe_code)]
        // SAFETY: Both descriptors remain live, and the optional output owns the returned texture.
        unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut image,
            )
        }
        .map_err(|e| format!("Create offscreen texture {w}x{h}: {e}"))?;
        image
            .map(Self::Offscreen)
            .ok_or_else(|| "Null offscreen texture".into())
    }

    /// Resize only after the previous submission fence has completed.
    pub fn resize(&mut self, device: &ID3D12Device, size: (u32, u32)) -> Result<(), String> {
        match self {
            Self::Window(chain) => {
                #[allow(unsafe_code)]
                // SAFETY: No submitted list or outstanding backbuffer reference survives the frame fence.
                unsafe {
                    chain.ResizeBuffers(
                        2,
                        size.0,
                        size.1,
                        DXGI_FORMAT_B8G8R8A8_UNORM,
                        DXGI_SWAP_CHAIN_FLAG(0),
                    )
                }
                .map_err(|e| format!("DXGI resize failed: {e}"))?;
            }
            Self::Offscreen(_) => {
                *self = Self::offscreen(device, size)
                    .map_err(|e| format!("Resize offscreen target: {e}"))?
            }
        }
        Ok(())
    }

    /// Retain a target reference through command submission and optional readback.
    pub fn current(&self) -> Result<ID3D12Resource, String> {
        match self {
            Self::Offscreen(image) => Ok(image.clone()),
            Self::Window(chain) => {
                #[allow(unsafe_code)]
                // SAFETY: The index comes from the same chain, which cannot resize during this call.
                unsafe { chain.GetBuffer(chain.GetCurrentBackBufferIndex()) }
                    .map_err(|e| format!("Acquire DXGI backbuffer: {e}"))
            }
        }
    }
}
