use super::render_target::FSceneTextures;
use super::simple::FSimpleElementBuffers;
use super::*;
use rhi::{EGBufferChannel, FGBufferVertex, FRHIBasePass};

use std::sync::{Arc, Weak};

#[derive(Clone)]
struct FMaterialPipeline {
    state: ID3D12PipelineState,
    root: ID3D12RootSignature,
    heap: Option<ID3D12DescriptorHeap>,
}

pub(super) struct FBasePass {
    root: ID3D12RootSignature,
    geometry: [ID3D12PipelineState; 3],
    vertex_code: Vec<u8>,
    permutations: Vec<(Weak<rhi::FRHIMaterialShader>, FMaterialPipeline)>,
    geometry_root: ID3D12RootSignature,
    materials: shader_resource_view::FMaterialViews,
    scalar: ID3D12PipelineState,
    resolve: ID3D12PipelineState,
    shared: Option<FSharedResources>,
    views: Vec<Option<FPassView>>,
}

struct FSharedResources {
    _white: FD3D12Texture,
    srv: ID3D12DescriptorHeap,
    quad: FSimpleElementBuffers,
}

struct FVertexStream {
    resource: ID3D12Resource,
    bytes: u32,
    vertices: Arc<Vec<FGBufferVertex>>,
}

struct FSection {
    visible: bool,
    pipeline: Option<FMaterialPipeline>,
    selection: Option<FMaterialPipeline>,
    first: u32,
    count: u32,
    textures: [Option<std::sync::Arc<shader_resource_view::FD3D12ShaderResourceView>>; 2],
}

struct FPassView {
    camera: [f32; 24],
    textures: FSceneTextures,
    stream: std::sync::Arc<FVertexStream>,
    sections: Vec<FSection>,
    translucent: Vec<(usize, f32)>,
    rect: [u32; 4],
    channel: EGBufferChannel,
    transform: [[f32; 4]; 4],
}

impl FVertexStream {
    const STRIDE: u32 = 80;

    /// Store position and three independent float4 interpolants in a shared vertex stream.
    fn new(rhi: &FD3D12DynamicRHI, vertices: &Arc<Vec<FGBufferVertex>>) -> Result<Self, String> {
        let bytes = u32::try_from(vertices.len())
            .ok()
            .and_then(|n| n.checked_mul(Self::STRIDE))
            .ok_or("GBuffer vertex buffer exceeds D3D12 limits")?;
        if bytes == 0 || !vertices.len().is_multiple_of(3) {
            return Err("Invalid GBuffer triangle count".into());
        }
        let resource = rhi
            .buffer(bytes as usize, D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate GBuffer vertices: {e}"))?;
        Self::write(&resource, vertices).map_err(|e| format!("Populate GBuffer stream: {e}"))?;
        Ok(Self {
            resource,
            bytes,
            vertices: Arc::clone(vertices),
        })
    }

    /// Pack the five vertex attributes into the input layout consumed by the material vertex shader.
    fn pack(vertex: &FGBufferVertex) -> [f32; 20] {
        let [x, y, z] = vertex.position;
        let [nx, ny, nz] = vertex.normal.map(|v| v * 0.5 + 0.5);
        let [a, b, c, d] = vertex.properties;
        let [r, g, blue] = vertex.base_color;
        let [[u, v], [s, t]] = vertex.coordinates;
        [
            x,
            y,
            z,
            1.,
            nx,
            ny,
            nz,
            vertex.primitive as f32,
            a,
            b,
            c,
            d,
            r,
            g,
            blue,
            1.,
            u,
            v,
            s,
            t,
        ]
    }

    /// Stream validated vertices directly to the new upload heap without a second staging buffer.
    fn write(resource: &ID3D12Resource, vertices: &[FGBufferVertex]) -> Result<(), String> {
        const {
            assert!(std::mem::size_of::<[f32; 20]>() == FVertexStream::STRIDE as usize);
        }
        let mut address = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: The fresh buffer is not in flight and its width covers all packed vertices.
        unsafe {
            if resource.GetDesc().Width / u64::from(Self::STRIDE) < vertices.len() as u64 {
                return Err("Insufficient GBuffer heap capacity".into());
            }
            resource
                .Map(0, Some(&D3D12_RANGE::default()), Some(&mut address))
                .map_err(|e| format!("Map vertex upload buffer: {e}"))?;
        }
        let mut result = Ok(());
        if address.is_null() {
            result = Err("Missing GBuffer mapping".into());
        } else {
            for (i, vertex) in vertices.iter().enumerate() {
                let packed = Self::pack(vertex);
                if !packed.iter().all(|v| v.is_finite()) {
                    result = Err(format!("Non-finite GBuffer attribute at vertex {i}"));
                    break;
                }
                #[allow(unsafe_code)]
                // SAFETY: Each index is inside the checked mapping and receives one disjoint record.
                unsafe {
                    address.cast::<[f32; 20]>().add(i).write_unaligned(packed);
                }
            }
        }
        #[allow(unsafe_code)]
        // SAFETY: The successful map is closed exactly once, including rejected geometry.
        unsafe {
            resource.Unmap(0, None);
        }
        result
    }

    /// Bind a single vertex stream across the material sections of all three targets.
    fn bind(&self, list: &ID3D12GraphicsCommandList) {
        #[allow(unsafe_code)]
        // SAFETY: The packed vertex allocation is an exact multiple of the configured stride.
        unsafe {
            let vb = D3D12_VERTEX_BUFFER_VIEW {
                BufferLocation: self.resource.GetGPUVirtualAddress(),
                SizeInBytes: self.bytes,
                StrideInBytes: Self::STRIDE,
            };
            list.IASetVertexBuffers(0, Some(&[vb]));
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        }
    }
}

impl FBasePass {
    /// Route each material interpolant through the native color mask shader and shared depth.
    pub(super) fn new(device: &ID3D12Device, vs: &[u8], ps: &[u8]) -> Result<Self, String> {
        let root = FSimpleElementBuffers::signature(device, true)
            .map_err(|e| format!("GBuffer signature: {e}"))?;
        let geometry_root = FSimpleElementBuffers::sampled_signature(device, true, true)
            .map_err(|e| format!("GBuffer wrap sampler: {e}"))?;
        let make = |index: usize, format: DXGI_FORMAT| {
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
        let [a, b, c, scalar] = [0, 1, 2, 3].map(|i| make(i, FSceneTextures::FORMATS[i]));
        let geometry = [
            a.map_err(|e| format!("GBufferA PSO: {e}"))?,
            b.map_err(|e| format!("GBufferB PSO: {e}"))?,
            c.map_err(|e| format!("GBufferC PSO: {e}"))?,
        ];
        let resolve = make(4, DXGI_FORMAT_R16G16B16A16_FLOAT)
            .map_err(|e| format!("GBuffer resolve PSO: {e}"))?;
        let scalar = scalar.map_err(|e| format!("GBuffer scalar PSO: {e}"))?;
        Ok(Self {
            root,
            geometry,
            geometry_root,
            vertex_code: vs.to_vec(),
            permutations: Vec::new(),
            materials: Default::default(),
            scalar,
            resolve,
            shared: None,
            views: Vec::new(),
        })
    }

    /// Reuse geometry across channel changes and recreate surfaces only on a resize.
    pub(super) fn prepare(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        primary: Option<&FRHIBasePass>,
        additional: &[rhi::FRHIView],
    ) -> Result<(), String> {
        self.materials.trim();
        self.permutations
            .retain(|(code, _)| code.strong_count() > 0);
        self.views.resize_with(1 + additional.len(), || None);
        let requests =
            std::iter::once(primary).chain(additional.iter().map(|v| v.base_pass.as_ref()));
        for (index, request) in requests.enumerate() {
            let previous = self.views[index].take();
            if let Some(pass) = request {
                let prepared = self
                    .prepare_view(rhi, index, previous, pass)
                    .map_err(|e| format!("Prepare pane {index}: {e}"))?;
                self.views[index] = Some(prepared);
            }
        }
        Ok(())
    }

    /// Keep attachment lifetimes independent while sharing identical geometry between panes.
    fn prepare_view(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        index: usize,
        previous: Option<FPassView>,
        pass: &FRHIBasePass,
    ) -> Result<FPassView, String> {
        let [l, t, w, h] = pass.rect;
        if w == 0
            || h == 0
            || w > rhi.size.0
            || h > rhi.size.1
            || l > rhi.size.0 - w
            || t > rhi.size.1 - h
            || pass.transform.as_flattened().iter().any(|v| !v.is_finite())
        {
            return Err(format!("Invalid GBuffer view {:?}", pass.rect));
        }
        if self.shared.is_none() {
            let (white, srv) = wireframe::FWireframePass::white(rhi)
                .map_err(|e| format!("GBuffer white material: {e}"))?;
            let quad = preview::FTexturePreview::geometry(rhi)
                .map_err(|e| format!("GBuffer resolve quad: {e}"))?;
            self.shared = Some(FSharedResources {
                _white: white,
                srv,
                quad,
            });
        }
        let cached = previous
            .as_ref()
            .filter(|old| {
                Arc::ptr_eq(&old.stream.vertices, &pass.vertices)
                    || old.stream.vertices == pass.vertices
            })
            .or_else(|| {
                self.views[..index].iter().flatten().find(|v| {
                    Arc::ptr_eq(&v.stream.vertices, &pass.vertices)
                        || v.stream.vertices == pass.vertices
                })
            });
        let stream = if let Some(other) = cached {
            other.stream.clone()
        } else {
            std::sync::Arc::new(
                FVertexStream::new(rhi, &pass.vertices)
                    .map_err(|e| format!("GBuffer vertex stream: {e}"))?,
            )
        };
        let textures = match previous {
            Some(old) if old.textures.color.sizes == [w, h] => old.textures,
            _ => {
                FSceneTextures::new(rhi, [w, h]).map_err(|e| format!("GBuffer allocation: {e}"))?
            }
        };
        let sections = self
            .prepare_sections(rhi, pass)
            .map_err(|e| format!("Bind GBuffer sections: {e}"))?;
        let [x, y, z] = pass.origin;
        let [a, b, c] = pass.forward;
        let mut camera = [0.; 24];
        camera[..8].copy_from_slice(&[x, y, z, pass.clock[0], a, b, c, pass.clock[1]]);
        camera[8..].copy_from_slice(pass.sv_position_to_translated_world.as_flattened());
        let mut translucent: Vec<_> = pass
            .sections
            .iter()
            .enumerate()
            .filter_map(|(index, section)| {
                section
                    .translucent_distance
                    .filter(|_| section.visible)
                    .map(|d| (index, d))
            })
            .collect();
        translucent.sort_by(|a, b| b.1.total_cmp(&a.1));
        Ok(FPassView {
            translucent,
            camera,
            textures,
            stream,
            sections,
            rect: pass.rect,
            transform: pass.transform,
            channel: pass.channel,
        })
    }

    /// Route translated positions, UVs and encoded normals through the native SimpleElement vertex stage.
    fn material_pipeline(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        code: &Arc<rhi::FRHIMaterialShader>,
    ) -> Result<FMaterialPipeline, String> {
        let key = std::sync::Arc::downgrade(code);
        if let Some((_, pipeline)) = self
            .permutations
            .iter()
            .find(|(owner, _)| owner.ptr_eq(&key))
        {
            return Ok(pipeline.clone());
        }
        let mut layout = FSimpleElementBuffers::layout();
        layout[1].AlignedByteOffset = 0;
        layout[2].AlignedByteOffset = 72;
        layout[3].Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
        layout[3].AlignedByteOffset = if code.tangent_space { 32 } else { 0 };
        layout[4].Format = DXGI_FORMAT_R32G32B32A32_FLOAT;
        layout[4].AlignedByteOffset = 16;
        let heap = self
            .materials
            .table(rhi, &code.resources)
            .map_err(|e| format!("Prepare material textures: {e}"))?;
        let count =
            u32::try_from(code.resources.len()).map_err(|e| format!("Texture count: {e}"))?;
        let root = if count <= 1 {
            self.geometry_root.clone()
        } else {
            FSimpleElementBuffers::texture_signature(&rhi.device, true, true, count)
                .map_err(|e| format!("Material texture range: {e}"))?
        };
        let state = FD3D12DynamicRHI::graphics_pipeline(
            &rhi.device,
            &root,
            &self.vertex_code,
            &code.code,
            |desc| {
                desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
                    pInputElementDescs: layout.as_ptr(),
                    NumElements: layout.len() as u32,
                };
                if code.attachment == 5 {
                    desc.RTVFormats[0] = FSceneTextures::FORMATS[FSceneTextures::SELECTION];
                } else if code.attachment == 4 {
                    desc.RTVFormats[0] = FSceneTextures::FORMATS[FSceneTextures::TRANSLUCENCY];
                    let blend = &mut desc.BlendState.RenderTarget[0];
                    blend.BlendEnable = TRUE;
                    blend.SrcBlend = D3D12_BLEND_ONE;
                    blend.DestBlend = D3D12_BLEND_INV_SRC_ALPHA;
                    blend.SrcBlendAlpha = D3D12_BLEND_ZERO;
                    blend.DestBlendAlpha = D3D12_BLEND_INV_SRC_ALPHA;
                } else if code.attachment == 3 {
                    desc.NumRenderTargets = 4;
                    for (i, index) in FSceneTextures::DEFERRED.into_iter().enumerate() {
                        desc.RTVFormats[i] = FSceneTextures::FORMATS[index];
                    }
                } else {
                    desc.RTVFormats[0] = FSceneTextures::FORMATS[code.attachment];
                }
                desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
                desc.DepthStencilState.DepthEnable = TRUE;
                desc.DepthStencilState.DepthWriteMask = if code.attachment == 4 {
                    D3D12_DEPTH_WRITE_MASK_ZERO
                } else {
                    D3D12_DEPTH_WRITE_MASK_ALL
                };
                desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_GREATER_EQUAL;
            },
        )
        .map_err(|e| format!("Create material PSO: {e}"))?;
        let pipeline = FMaterialPipeline { heap, root, state };
        self.permutations.push((key, pipeline.clone()));
        Ok(pipeline)
    }

    /// Validate complete triangle coverage and resolve only the material resources in use.
    fn prepare_sections(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        pass: &FRHIBasePass,
    ) -> Result<Vec<FSection>, String> {
        let mut sections = Vec::with_capacity(pass.sections.len());
        let mut cursor = 0;
        for section in &pass.sections {
            if section.first != cursor || section.count == 0 || !section.count.is_multiple_of(3) {
                return Err(format!("Invalid section at vertex {cursor}"));
            }
            cursor = cursor
                .checked_add(section.count)
                .ok_or("GBuffer section range overflow")?;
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
            let pipeline = if let Some(code) = &section.pixel_shader {
                let expected = match section.translucent_distance {
                    Some(d)
                        if d.is_finite()
                            && d >= 0.
                            && matches!(pass.channel, EGBufferChannel::Deferred) =>
                    {
                        4
                    }
                    Some(_) => {
                        return Err(format!("Invalid translucent section at {}", section.first));
                    }
                    None => pass.channel.attachment(),
                };
                if code.attachment != expected {
                    return Err("Material permutation requested on another attachment".into());
                }
                Some(
                    self.material_pipeline(rhi, code)
                        .map_err(|e| format!("Section {}: {e}", section.first))?,
                )
            } else {
                None
            };
            let selection = if let Some(code) = &section.selection_depth {
                if code.attachment != 5 || !matches!(pass.channel, EGBufferChannel::Deferred) {
                    return Err(format!(
                        "Invalid selection permutation at {}",
                        section.first
                    ));
                }
                Some(
                    self.material_pipeline(rhi, code)
                        .map_err(|e| format!("Selection section {}: {e}", section.first))?,
                )
            } else {
                None
            };
            sections.push(FSection {
                selection,
                visible: section.visible && section.translucent_distance.is_none(),
                pipeline,
                first: section.first,
                count: section.count,
                textures,
            });
        }
        if cursor as usize != pass.vertices.len() {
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
        channel: Option<usize>,
    ) {
        let weights = preview::FTexturePreview::weights(channel);
        #[allow(unsafe_code)]
        // SAFETY: The root signature declares two vertex matrices and twenty pixel constants.
        unsafe {
            list.SetGraphicsRoot32BitConstants(0, 16, transform.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(0, 16, transform.as_ptr().cast(), 16);
            list.SetGraphicsRoot32BitConstants(2, 20, weights.as_ptr().cast(), 0);
        }
    }

    /// Coalesce adjacent sections with the same SRV without changing depth or primitive order.
    fn draw_sections(
        &self,
        list: &ID3D12GraphicsCommandList,
        view: &FPassView,
        attachment: usize,
        white: &ID3D12DescriptorHeap,
        default_pipeline: &ID3D12PipelineState,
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
        let mut cursor = 0;
        while let Some(section) = view.sections.get(cursor) {
            if !section.visible {
                cursor += 1;
                continue;
            }
            let binding = heap(section);
            let mut count = section.count;
            cursor += 1;
            while let Some(next) = view.sections.get(cursor) {
                if !next.visible
                    || heap(next) != binding
                    || next.pipeline.as_ref().map(|p| &p.state)
                        != section.pipeline.as_ref().map(|p| &p.state)
                {
                    break;
                }
                count += next.count;
                cursor += 1;
            }
            #[allow(unsafe_code)]
            // SAFETY: Verified contiguous vertex ranges and retained heaps survive the submission fence.
            unsafe {
                if let Some(pso) = &section.pipeline {
                    list.SetGraphicsRootSignature(&pso.root);
                    Self::constants(list, &view.transform, None);
                    list.SetPipelineState(&pso.state);
                    list.SetGraphicsRoot32BitConstants(2, 24, view.camera.as_ptr().cast(), 0);
                } else {
                    list.SetGraphicsRootSignature(&self.geometry_root);
                    Self::constants(list, &view.transform, None);
                    list.SetPipelineState(default_pipeline);
                }
                list.SetDescriptorHeaps(&[Some(binding.clone())]);
                list.SetGraphicsRootDescriptorTable(
                    1,
                    binding.GetGPUDescriptorHandleForHeapStart(),
                );
                list.DrawInstanced(count, 1, section.first, 0);
            }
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

    /// Submit opaque and masked sections under a common reversed-Z depth test.
    pub(super) fn record_deferred(&self, list: &ID3D12GraphicsCommandList) -> Result<(), String> {
        let view = self
            .views
            .first()
            .and_then(Option::as_ref)
            .ok_or("Missing primary GBuffer")?;
        let shared = self.shared.as_ref().ok_or("Missing BasePass resources")?;
        if view.sections.iter().any(|s| s.pipeline.is_none()) {
            return Err("Missing MRT shader".into());
        }
        view.stream.bind(list);
        view.textures.bind_deferred(list);
        self.draw_sections(list, view, 0, &shared.srv, &self.geometry[0]);
        view.textures.bind_translucency(list);
        for &(index, _) in &view.translucent {
            let section = &view.sections[index];
            let pso = section
                .pipeline
                .as_ref()
                .ok_or("Missing translucent material PSO")?;
            Self::draw_material(list, view, section, pso, &shared.srv);
        }
        view.textures.bind_selection(list);
        for section in &view.sections {
            if let Some(pso) = &section.selection {
                Self::draw_material(list, view, section, pso, &shared.srv);
            }
        }
        Ok(())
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
            Self::constants(list, &view.transform, None);
            list.SetPipelineState(&pso.state);
            list.SetGraphicsRoot32BitConstants(2, 24, view.camera.as_ptr().cast(), 0);
            list.SetDescriptorHeaps(&[Some(binding.clone())]);
            list.SetGraphicsRootDescriptorTable(1, binding.GetGPUDescriptorHandleForHeapStart());
            list.DrawInstanced(section.count, 1, section.first, 0);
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
                Self::constants(list, &identity, Some(component));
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
        Self::constants(list, &identity, None);
        textures.sample(list, input, &shared.quad);
        textures.color.finish(list);
        Ok(())
    }
}
