use super::{simple::FSimpleElementBuffers, *};
use rhi::{ERHIMeshBlend, FRHIMeshPreview};
use std::sync::Arc;

struct FPreviewDepth {
    size: (u32, u32),
    resource: ID3D12Resource,
    readonly: D3D12_CPU_DESCRIPTOR_HANDLE,
    tables: Vec<FParticleTable>,
    scene: Option<ID3D12Resource>,
    dsv: ID3D12DescriptorHeap,
}

impl FPreviewDepth {
    /// Match the swap chain dimensions for direct depth-tested drawing into the Slate window.
    fn new(device: &ID3D12Device, size: (u32, u32)) -> Result<Self, String> {
        let depth = hit_proxy::FSelectionTargets::depth_texture(
            device,
            [size.0, size.1],
            DXGI_FORMAT_R32_TYPELESS,
        )
        .map_err(|e| format!("Mesh preview depth: {e}"))?;
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
            NumDescriptors: 2,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: Both DSV slots and their typeless texture survive all draws for this view.
        let (dsv, readonly) = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Mesh preview DSV: {e}"))?;
            let mut view = D3D12_DEPTH_STENCIL_VIEW_DESC {
                Format: DXGI_FORMAT_D32_FLOAT,
                ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            let mut handle = heap.GetCPUDescriptorHandleForHeapStart();
            device.CreateDepthStencilView(&depth, Some(&view), handle);
            handle.ptr += device.GetDescriptorHandleIncrementSize(desc.Type) as usize;
            view.Flags = D3D12_DSV_FLAG_READ_ONLY_DEPTH;
            device.CreateDepthStencilView(&depth, Some(&view), handle);
            (heap, handle)
        };
        Ok(Self {
            size,
            resource: depth,
            readonly,
            tables: Vec::new(),
            scene: None,
            dsv,
        })
    }
}

#[derive(Default)]
struct FParticleResources {
    images: Vec<Arc<preview::FResidentImage>>,
    cube: Option<Arc<FD3D12Texture>>,
}

struct FResidentCube {
    source: std::sync::Weak<rhi::FRHIMeshTexture>,
    resource: Arc<FD3D12Texture>,
}

struct FParticleTable {
    image: std::sync::Weak<preview::FResidentImage>,
    auxiliary: Vec<std::sync::Weak<preview::FResidentImage>>,
    cube: Option<std::sync::Weak<FD3D12Texture>>,
    heap: ID3D12DescriptorHeap,
}

impl FPreviewDepth {
    /// Cache paired descriptors for the lifetime of the texture and this depth allocation.
    fn table(
        &self,
        image: &Arc<preview::FResidentImage>,
        resources: &FParticleResources,
    ) -> Option<&ID3D12DescriptorHeap> {
        let source = Arc::downgrade(image);
        self.tables
            .iter()
            .find(|row| {
                row.image.ptr_eq(&source)
                    && row.auxiliary.len() == resources.images.len()
                    && row
                        .auxiliary
                        .iter()
                        .zip(&resources.images)
                        .all(|(key, img)| std::ptr::eq(key.as_ptr(), Arc::as_ptr(img)))
                    && row.cube.as_ref().map(std::sync::Weak::as_ptr)
                        == resources.cube.as_ref().map(Arc::as_ptr)
            })
            .map(|row| &row.heap)
    }

    /// Write the material and scene depth into consecutive slots in one shader-visible heap.
    fn bind(
        &mut self,
        device: &ID3D12Device,
        image: &Arc<preview::FResidentImage>,
        resources: &FParticleResources,
    ) -> Result<(), String> {
        if self.table(image, resources).is_some() {
            return Ok(());
        }
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 9,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_FLOAT,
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
        // SAFETY: The frame retains the color texture and depth surface while the paired table is bound.
        let heap = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Particle SRV heap: {e}"))?;
            let mut h = heap.GetCPUDescriptorHandleForHeapStart();
            device.CreateShaderResourceView(&image.texture.resource, None, h);
            h.ptr += device.GetDescriptorHandleIncrementSize(desc.Type) as usize;
            device.CreateShaderResourceView(&self.resource, Some(&view), h);
            let stride = device.GetDescriptorHandleIncrementSize(desc.Type) as usize;
            h.ptr += stride;
            device.CreateShaderResourceView(
                &resources.images.first().unwrap_or(image).texture.resource,
                None,
                h,
            );
            h.ptr += stride;
            device.CreateShaderResourceView(
                self.scene.as_ref().unwrap_or(&image.texture.resource),
                None,
                h,
            );
            for slot in 1..5 {
                h.ptr += stride;
                device.CreateShaderResourceView(
                    &resources.images.get(slot).unwrap_or(image).texture.resource,
                    None,
                    h,
                );
            }
            h.ptr += stride;
            let cube_view = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURECUBE,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    TextureCube: D3D12_TEXCUBE_SRV {
                        MipLevels: resources
                            .cube
                            .as_ref()
                            .map_or(1, |c| u32::from(c.desc().num_mips)),
                        ..Default::default()
                    },
                },
            };
            device.CreateShaderResourceView(
                resources.cube.as_ref().map(|c| &c.resource),
                Some(&cube_view),
                h,
            );
            heap
        };
        self.tables.push(FParticleTable {
            image: Arc::downgrade(image),
            auxiliary: resources.images.iter().map(Arc::downgrade).collect(),
            cube: resources.cube.as_ref().map(Arc::downgrade),
            heap,
        });
        Ok(())
    }

    /// Keep reversed depth testing active while the particle material samples the same surface.
    fn sample(
        &self,
        list: &ID3D12GraphicsCommandList,
        rtv: &D3D12_CPU_DESCRIPTOR_HANDLE,
        read: bool,
    ) {
        let write = D3D12_RESOURCE_STATE_DEPTH_WRITE;
        let sample = D3D12_RESOURCE_STATE_DEPTH_READ | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        let (from, to) = if read {
            (write, sample)
        } else {
            (sample, write)
        };
        FD3D12DynamicRHI::transition(list, &self.resource, from, to);
        #[allow(unsafe_code)]
        // SAFETY: The selected DSV matches the resource state and both handles belong to the active frame.
        unsafe {
            let dsv = if read {
                self.readonly
            } else {
                self.dsv.GetCPUDescriptorHandleForHeapStart()
            };
            list.OMSetRenderTargets(1, Some(rtv), false, Some(&dsv));
        }
    }
}

struct FDepthStream {
    buffers: FSimpleElementBuffers,
    source: rhi::FRHIDepthStream,
}

impl FDepthStream {
    /// Retain independent allocations across visibility changes and spline deformation.
    fn prepare(
        current: &mut Option<Self>,
        rhi: &FD3D12DynamicRHI,
        stream: Option<&rhi::FRHIDepthStream>,
        scratch: &mut Vec<u8>,
    ) -> Result<(), String> {
        let Some(next) = stream else {
            *current = None;
            return Ok(());
        };
        if !next.indices.len().is_multiple_of(3) {
            return Err("Incomplete depth triangle".into());
        }
        if let Some(active) = current
            && active.buffers.fits(next.vertices.len(), next.indices.len())
        {
            let vertices = !Arc::ptr_eq(&active.source.vertices, &next.vertices);
            let indices = !Arc::ptr_eq(&active.source.indices, &next.indices);
            if vertices || indices {
                active
                    .buffers
                    .stream(&next.vertices, &next.indices, vertices, indices, scratch)
                    .map_err(|e| format!("Update occluders: {e}"))?;
                active.source = next.clone();
            }
        } else {
            let buffers = FSimpleElementBuffers::new(rhi, &next.vertices, &next.indices)
                .map_err(|e| format!("Create occluders: {e}"))?;
            *current = Some(Self {
                buffers,
                source: next.clone(),
            });
        }
        Ok(())
    }
}

struct FResidentSection {
    source: std::sync::Weak<rhi::FRHIMeshTexture>,
    resource: Arc<preview::FResidentImage>,
}

pub(super) struct FMeshPreview {
    root: ID3D12RootSignature,
    particle_root: ID3D12RootSignature,
    fade: Option<[ID3D12PipelineState; 2]>,
    pipeline: ID3D12PipelineState,
    masked: Option<ID3D12PipelineState>,
    translucent: Option<ID3D12PipelineState>,
    additive: Option<ID3D12PipelineState>,
    depth_only: ID3D12PipelineState,
    occluders: [Option<FDepthStream>; 2],
    white: Option<(FD3D12Texture, ID3D12DescriptorHeap)>,
    depth: Option<FPreviewDepth>,
    mesh: Option<FSimpleElementBuffers>,
    frame: Option<FRHIMeshPreview>,
    scratch: Vec<u8>,
    textures: Vec<Option<Arc<preview::FResidentImage>>>,
    auxiliaries: Vec<FParticleResources>,
    cubes: Vec<FResidentCube>,
    uniforms: Vec<Option<uniform_buffer::FD3D12UniformBuffer>>,
    resident: Vec<FResidentSection>,
}

impl FMeshPreview {
    /// Bind native SimpleElement stages with a writable reversed depth attachment.
    pub(super) fn new(
        device: &ID3D12Device,
        vertex: &[u8],
        pixel: &[u8],
        masked: Option<&[u8]>,
        fade_pixel: Option<&[u8]>,
    ) -> Result<Self, String> {
        let root = FSimpleElementBuffers::sampled_signature(device, true, true)
            .map_err(|e| format!("Mesh signature: {e}"))?;
        let particle_root = FSimpleElementBuffers::particle_signature(device)
            .map_err(|e| format!("Soft particles: {e}"))?;
        let elements = FSimpleElementBuffers::layout();
        let pipeline_for =
            |root: &ID3D12RootSignature, mask, pixel: &[u8], destination: Option<D3D12_BLEND>| {
                FD3D12DynamicRHI::graphics_pipeline(device, root, vertex, pixel, |desc| {
                    desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
                        pInputElementDescs: elements.as_ptr(),
                        NumElements: elements.len() as u32,
                    };
                    desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
                    desc.DepthStencilState.DepthEnable = TRUE;
                    desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
                    desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_GREATER_EQUAL;
                    desc.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
                    let target = &mut desc.BlendState.RenderTarget[0];
                    target.RenderTargetWriteMask = mask;
                    if let Some(destination) = destination {
                        desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
                        target.BlendEnable = TRUE;
                        target.SrcBlend = D3D12_BLEND_SRC_ALPHA;
                        target.DestBlend = destination;
                        target.BlendOp = D3D12_BLEND_OP_ADD;
                        target.SrcBlendAlpha = D3D12_BLEND_ZERO;
                        target.DestBlendAlpha = D3D12_BLEND_ONE;
                        target.BlendOpAlpha = D3D12_BLEND_OP_ADD;
                    }
                })
            };
        let fade = fade_pixel
            .map(|ps| -> Result<_, String> {
                let additive = pipeline_for(&particle_root, 7, ps, Some(D3D12_BLEND_ONE))
                    .map_err(|e| format!("Soft additive PSO: {e}"))?;
                let translucent =
                    pipeline_for(&particle_root, 7, ps, Some(D3D12_BLEND_INV_SRC_ALPHA))
                        .map_err(|e| format!("Soft translucent PSO: {e}"))?;
                Ok([additive, translucent])
            })
            .transpose()
            .map_err(|e| format!("Depth fade: {e}"))?;
        let create = |mask, pixel: &[u8], blend| pipeline_for(&root, mask, pixel, blend);
        let depth_only = create(0, pixel, None).map_err(|e| format!("Mesh depth pipeline: {e}"))?;
        let pipeline = create(7, pixel, None).map_err(|e| format!("Mesh preview pipeline: {e}"))?;
        Ok(Self {
            particle_root,
            fade,
            root: root.clone(),
            pipeline,
            translucent: masked
                .map(|ps| create(7, ps, Some(D3D12_BLEND_INV_SRC_ALPHA)))
                .transpose()
                .map_err(|e| format!("Translucent sprite PSO: {e}"))?,
            additive: masked
                .map(|ps| create(7, ps, Some(D3D12_BLEND_ONE)))
                .transpose()
                .map_err(|e| format!("Additive sprite PSO: {e}"))?,
            masked: masked
                .map(|ps| create(7, ps, None))
                .transpose()
                .map_err(|e| format!("Masked element PSO: {e}"))?,
            depth_only,
            occluders: [None, None],
            white: None,
            depth: None,
            mesh: None,
            frame: None,
            scratch: Vec::new(),
            textures: Vec::new(),
            auxiliaries: Vec::new(),
            cubes: Vec::new(),
            uniforms: Vec::new(),
            resident: Vec::new(),
        })
    }

    /// Require an exact partition of the index stream before issuing subrange draws.
    fn validate_sections(frame: &FRHIMeshPreview) -> Result<(), String> {
        if frame.sections.is_empty() {
            return Ok(());
        }
        let mut cursor = 0u32;
        for (i, section) in frame.sections.iter().enumerate() {
            if section.first != cursor || section.count == 0 || !section.count.is_multiple_of(3) {
                return Err(format!("Invalid triangle range for material {i}"));
            }
            cursor = cursor
                .checked_add(section.count)
                .ok_or("Material range overflow")?;
        }
        if cursor as usize != frame.indices.len() {
            return Err("Incomplete material index ranges".into());
        }
        Ok(())
    }

    /// Retain one upload per shared material texture, independent of its sampler slot.
    fn resident_image(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        texture: &Arc<rhi::FRHIMeshTexture>,
    ) -> Result<Arc<preview::FResidentImage>, String> {
        let source = Arc::downgrade(texture);
        if let Some(entry) = self
            .resident
            .iter()
            .find(|entry| entry.source.ptr_eq(&source))
        {
            return Ok(entry.resource.clone());
        }
        let resource = Arc::new(
            preview::FResidentImage::material(rhi, texture)
                .map_err(|e| format!("Material image: {e}"))?,
        );
        self.resident.push(FResidentSection {
            source,
            resource: resource.clone(),
        });
        Ok(resource)
    }

    /// Share complete face arrays across draws that reference the same environment.
    fn resident_cube(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        texture: &Arc<rhi::FRHIMeshTexture>,
    ) -> Result<Arc<FD3D12Texture>, String> {
        let source = Arc::downgrade(texture);
        if let Some(entry) = self.cubes.iter().find(|entry| entry.source.ptr_eq(&source)) {
            return Ok(entry.resource.clone());
        }
        let resource = Arc::new(
            rhi.create_texture_cube(texture)
                .map_err(|e| format!("Material cube: {e}"))?,
        );
        self.cubes.push(FResidentCube {
            source,
            resource: resource.clone(),
        });
        Ok(resource)
    }

    /// Collect the ordered sampler bindings for all sprite draws before recording commands.
    fn upload_particle_resources(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        frame: &FRHIMeshPreview,
    ) -> Result<(), String> {
        self.cubes.retain(|row| row.source.strong_count() != 0);
        self.resident.retain(|row| row.source.strong_count() != 0);
        self.auxiliaries.clear();
        for (index, section) in frame.sections.iter().enumerate() {
            let mut resources = FParticleResources::default();
            if let Some(program) = &section.particle {
                program
                    .validate(section.count)
                    .map_err(|e| format!("Particle section {index}: {e}"))?;
                for image in &program.auxiliary {
                    resources.images.push(
                        self.resident_image(rhi, image)
                            .map_err(|e| format!("Sprite {index}: {e}"))?,
                    );
                }
                if let Some(cube) = &program.cube {
                    resources.cube = Some(
                        self.resident_cube(rhi, cube)
                            .map_err(|e| format!("Sprite environment {index}: {e}"))?,
                    );
                }
            }
            self.auxiliaries.push(resources);
        }
        Ok(())
    }

    /// Reuse resident vertex and index streams across orbit, layout and clip changes.
    pub(super) fn prepare(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        request: Option<FRHIMeshPreview>,
    ) -> Result<(), String> {
        let Some(frame) = request else {
            self.frame = None;
            self.textures.clear();
            self.auxiliaries.clear();
            self.uniforms.clear();
            self.resident
                .retain(|entry| entry.source.strong_count() != 0);
            self.mesh = None;
            self.occluders = [None, None];
            self.depth = None;
            return Ok(());
        };
        let [x, y, u, v] = frame.rect;
        if u <= x
            || v <= y
            || !frame.indices.len().is_multiple_of(3)
            || frame
                .transform
                .as_flattened()
                .iter()
                .any(|n| !n.is_finite())
        {
            return Err("Invalid skeletal preview geometry".into());
        }
        if frame.sections.iter().any(|s| match s.blend {
            ERHIMeshBlend::Opaque => false,
            ERHIMeshBlend::Masked(v) => !v.is_finite() || self.masked.is_none(),
            ERHIMeshBlend::SubUV { fade: None, .. } => self.fade.is_none() || s.texture.is_none(),
            ERHIMeshBlend::SubUV {
                fade: Some(distance),
                ..
            }
            | ERHIMeshBlend::DepthFade { distance, .. } => {
                self.fade.is_none()
                    || s.texture.is_none()
                    || !distance.is_finite()
                    || distance <= 0.
                    || frame.transform[3][2] <= 0.
            }
            ERHIMeshBlend::Translucent => self.translucent.is_none(),
            ERHIMeshBlend::Additive => self.additive.is_none(),
        }) {
            return Err("Missing element shader or invalid clip reference".into());
        }
        Self::validate_sections(&frame).map_err(|e| format!("Mesh sections: {e}"))?;
        let replacement = if self.frame.as_ref().is_some_and(|old| {
            Arc::ptr_eq(&old.sections, &frame.sections)
                || old.sections.len() == frame.sections.len()
                    && old
                        .sections
                        .iter()
                        .zip(frame.sections.iter())
                        .all(|(a, b)| match (&a.texture, &b.texture) {
                            (Some(x), Some(y)) => Arc::ptr_eq(x, y),
                            (None, None) => true,
                            _ => false,
                        })
        }) {
            None
        } else {
            Some(
                frame
                    .sections
                    .iter()
                    .map(|section| {
                        section
                            .texture
                            .as_ref()
                            .map(|image| self.resident_image(rhi, image))
                            .transpose()
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| format!("Mesh materials: {e}"))?,
            )
        };
        self.upload_particle_resources(rhi, &frame)
            .map_err(|e| format!("Sprite samplers: {e}"))?;
        self.uniforms.clear();
        for section in frame.sections.iter() {
            let (distance, atlas) = match section.blend {
                ERHIMeshBlend::DepthFade { distance, .. } => (Some(distance), false),
                ERHIMeshBlend::SubUV { fade, .. } => (fade, true),
                _ => {
                    self.uniforms.push(None);
                    continue;
                }
            };
            let mut vectors = vec![[
                frame.transform[3][2],
                distance.map_or(0., f32::recip),
                f32::from(atlas),
                f32::from(section.particle.is_some()),
            ]];
            if let Some(pixel) = &section.particle {
                vectors.push(frame.rect.map(|v| v as f32));
                vectors.extend_from_slice(&pixel.constants);
            }
            self.uniforms.push(
                uniform_buffer::FD3D12UniformBuffer::material(rhi, &vectors)
                    .map_err(|e| format!("Particle uniforms: {e}"))?,
            );
        }
        if let Some(depth) = &frame.scene_depth {
            if depth
                .transform
                .as_flattened()
                .iter()
                .any(|v| !v.is_finite())
            {
                return Err("Invalid scene depth transform".into());
            }
            for (slot, source) in [depth.stationary.as_ref(), depth.moving.as_ref()]
                .into_iter()
                .enumerate()
            {
                FDepthStream::prepare(&mut self.occluders[slot], rhi, source, &mut self.scratch)
                    .map_err(|e| format!("Scene depth stream {slot}: {e}"))?;
            }
        } else {
            self.occluders = [None, None]
        }
        if self.white.is_none() {
            self.white = Some(
                wireframe::FWireframePass::white(rhi)
                    .map_err(|e| format!("Mesh preview source: {e}"))?,
            );
        }
        if let (Some(old), Some(mesh)) = (&self.frame, &mut self.mesh)
            && mesh.fits(frame.vertices.len(), frame.indices.len())
        {
            mesh.update(old, &frame, &mut self.scratch)
                .map_err(|e| format!("Stream mesh sections: {e}"))?;
        } else {
            self.mesh = Some(
                FSimpleElementBuffers::new(rhi, &frame.vertices, &frame.indices)
                    .map_err(|e| format!("Upload posed mesh: {e}"))?,
            );
        }
        if let Some(textures) = replacement {
            self.textures = textures
        }
        self.frame = Some(frame);
        Ok(())
    }

    /// Recreate depth storage after presentation resizing and before command recording.
    pub(super) fn resize(&mut self, device: &ID3D12Device, size: (u32, u32)) -> Result<(), String> {
        if self.frame.is_some() && self.depth.as_ref().is_none_or(|depth| depth.size != size) {
            self.depth =
                Some(FPreviewDepth::new(device, size).map_err(|e| format!("Resize preview: {e}"))?);
        }
        if let (Some(frame), Some(depth)) = (&self.frame, &mut self.depth) {
            if frame
                .sections
                .iter()
                .any(|s| s.particle.as_ref().is_some_and(|p| p.refractive))
                && depth.scene.is_none()
            {
                let target = Presentation::offscreen(device, size)
                    .map_err(|e| format!("Allocate refraction color: {e}"))?;
                depth.scene = Some(
                    target
                        .current()
                        .map_err(|e| format!("Bind scene copy: {e}"))?,
                );
                depth.tables.clear();
            }
            depth.tables.retain(|row| {
                row.image.strong_count() != 0
                    && row.auxiliary.iter().all(|v| v.strong_count() != 0)
                    && row.cube.as_ref().is_none_or(|v| v.strong_count() != 0)
            });
            for ((section, texture), (resources, uniform)) in frame
                .sections
                .iter()
                .zip(&self.textures)
                .zip(self.auxiliaries.iter().zip(&self.uniforms))
            {
                if matches!(
                    section.blend,
                    ERHIMeshBlend::DepthFade { .. } | ERHIMeshBlend::SubUV { .. }
                ) {
                    let image = texture.as_ref().ok_or("No soft particle material")?;
                    if uniform.is_none() {
                        return Err("Unbound particle parameters".into());
                    }
                    depth
                        .bind(device, image, resources)
                        .map_err(|e| format!("Depth fade texture: {e}"))?;
                }
            }
        }
        Ok(())
    }

    /// Restrict the mesh pass to the visible pieces of the editor viewport.
    pub(super) fn draw(
        &self,
        list: &ID3D12GraphicsCommandList,
        heap: &ID3D12DescriptorHeap,
        target: &ID3D12Resource,
    ) {
        let (Some(frame), Some(mesh), Some(depth), Some((_, srv))) =
            (&self.frame, &self.mesh, &self.depth, &self.white)
        else {
            return;
        };
        if frame.regions.is_empty()
            || frame.rect[2] <= 0
            || frame.rect[3] <= 0
            || frame.rect[0] >= depth.size.0 as i32
            || frame.rect[1] >= depth.size.1 as i32
        {
            return;
        }
        let [x, y, u, v] = frame.rect;
        let weights = preview::FTexturePreview::weights(None);
        #[allow(unsafe_code)]
        // SAFETY: The window RTV, matching depth texture and all bound streams survive submission.
        unsafe {
            let capture = depth.scene.as_ref().filter(|_| {
                frame
                    .sections
                    .iter()
                    .any(|s| s.particle.as_ref().is_some_and(|p| p.refractive))
            });
            if let Some(scene) = capture {
                FD3D12DynamicRHI::transition(
                    list,
                    target,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                );
                FD3D12DynamicRHI::transition(
                    list,
                    scene,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                );
                list.CopyResource(scene, target);
                FD3D12DynamicRHI::transition(
                    list,
                    scene,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                );
                FD3D12DynamicRHI::transition(
                    list,
                    target,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                );
            }
            let rtv = heap.GetCPUDescriptorHandleForHeapStart();
            let dsv = depth.dsv.GetCPUDescriptorHandleForHeapStart();
            list.OMSetRenderTargets(1, Some(&rtv), false, Some(&dsv));
            list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0., 0, &[]);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: x as f32,
                TopLeftY: y as f32,
                Width: (u - x) as f32,
                Height: (v - y) as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]);
            list.SetGraphicsRootSignature(&self.root);
            list.SetDescriptorHeaps(&[Some(srv.clone())]);
            list.SetGraphicsRootDescriptorTable(1, srv.GetGPUDescriptorHandleForHeapStart());
            list.SetGraphicsRoot32BitConstants(2, 20, weights.as_ptr().cast(), 0);
            if let Some(scene) = &frame.scene_depth {
                list.SetPipelineState(&self.depth_only);
                list.SetGraphicsRoot32BitConstants(0, 16, scene.transform.as_ptr().cast(), 0);
                list.SetGraphicsRoot32BitConstants(0, 16, scene.transform.as_ptr().cast(), 16);
                list.RSSetScissorRects(&[RECT {
                    left: x.max(0),
                    top: y.max(0),
                    right: u.min(depth.size.0 as i32),
                    bottom: v.min(depth.size.1 as i32),
                }]);
                for stream in self.occluders.iter().flatten() {
                    stream.buffers.draw(list)
                }
            }
            list.SetPipelineState(&self.pipeline);
            list.SetGraphicsRoot32BitConstants(0, 16, frame.transform.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(0, 16, frame.transform.as_ptr().cast(), 16);
            for &[left, top, right, bottom] in &frame.regions {
                let left = left.max(x).max(0);
                let top = top.max(y).max(0);
                let right = right.min(u).min(depth.size.0 as i32);
                let bottom = bottom.min(v).min(depth.size.1 as i32);
                if left >= right || top >= bottom {
                    continue;
                }
                list.RSSetScissorRects(&[RECT {
                    left,
                    top,
                    right,
                    bottom,
                }]);
                if frame.sections.is_empty() {
                    mesh.draw(list);
                    continue;
                }
                let mut sampling = false;
                for ((section, texture), (resources, uniform)) in frame
                    .sections
                    .iter()
                    .zip(&self.textures)
                    .zip(self.auxiliaries.iter().zip(&self.uniforms))
                {
                    let soft = matches!(
                        section.blend,
                        ERHIMeshBlend::DepthFade { .. } | ERHIMeshBlend::SubUV { .. }
                    );
                    if soft != sampling {
                        depth.sample(list, &rtv, soft);
                        list.SetGraphicsRootSignature(if soft {
                            &self.particle_root
                        } else {
                            &self.root
                        });
                        list.SetGraphicsRoot32BitConstants(
                            0,
                            16,
                            frame.transform.as_ptr().cast(),
                            0,
                        );
                        list.SetGraphicsRoot32BitConstants(
                            0,
                            16,
                            frame.transform.as_ptr().cast(),
                            16,
                        );
                        sampling = soft;
                    }
                    let heap = if soft {
                        let Some(table) = texture
                            .as_ref()
                            .and_then(|image| depth.table(image, resources))
                        else {
                            debug_assert!(false, "Missing prepared particle SRVs");
                            continue;
                        };
                        table
                    } else {
                        texture.as_ref().map_or(srv, |image| &image.srv)
                    };
                    list.SetDescriptorHeaps(&[Some(heap.clone())]);
                    list.SetGraphicsRootDescriptorTable(
                        1,
                        heap.GetGPUDescriptorHandleForHeapStart(),
                    );
                    let state = match section.blend {
                        ERHIMeshBlend::DepthFade { translucent, .. }
                        | ERHIMeshBlend::SubUV { translucent, .. } => {
                            if let Some(uniform) = uniform {
                                uniform.bind(list)
                            }
                            self.fade
                                .as_ref()
                                .map(|states| (&states[usize::from(translucent)], 0., 0.))
                        }
                        ERHIMeshBlend::Opaque => None,
                        ERHIMeshBlend::Masked(clip) => {
                            self.masked.as_ref().map(|ps| (ps, clip, 1.))
                        }
                        ERHIMeshBlend::Translucent => {
                            self.translucent.as_ref().map(|ps| (ps, 0., 0.))
                        }
                        ERHIMeshBlend::Additive => self.additive.as_ref().map(|ps| (ps, 0., 0.)),
                    };
                    if let Some((masked, reference, opaque)) = state {
                        let mut constants = [0_f32; 20];
                        constants[7] = 1.;
                        constants[8] = opaque;
                        constants[9] = 1.;
                        constants[13] = reference;
                        list.SetPipelineState(masked);
                        list.SetGraphicsRoot32BitConstants(2, 20, constants.as_ptr().cast(), 0);
                    } else {
                        list.SetPipelineState(&self.pipeline);
                        list.SetGraphicsRoot32BitConstants(2, 20, weights.as_ptr().cast(), 0);
                    }
                    mesh.draw_section(list, section.first, section.count)
                }
                if sampling {
                    depth.sample(list, &rtv, false);
                    list.SetGraphicsRootSignature(&self.root);
                    list.SetGraphicsRoot32BitConstants(0, 16, frame.transform.as_ptr().cast(), 0);
                    list.SetGraphicsRoot32BitConstants(0, 16, frame.transform.as_ptr().cast(), 16);
                }
            }
            if let Some(scene) = capture {
                FD3D12DynamicRHI::transition(
                    list,
                    scene,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_COMMON,
                )
            }
        }
    }
}
