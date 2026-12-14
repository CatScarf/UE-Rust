use super::render_target::FSceneTextures;
use super::simple::FSimpleElementBuffers;
use super::*;
use rhi::{EGBufferChannel, FGBufferVertex, FRHIBasePass};

pub(super) struct FBasePass {
    root: ID3D12RootSignature,
    geometry: [ID3D12PipelineState; 3],
    geometry_root: ID3D12RootSignature,
    materials: shader_resource_view::FMaterialViews,
    scalar: ID3D12PipelineState,
    resolve: ID3D12PipelineState,
    shared: Option<FSharedResources>,
    textures: Option<FSceneTextures>,
    stream: Option<FVertexStream>,
    view: Option<FPassView>,
}

struct FSharedResources {
    _white: FD3D12Texture,
    srv: ID3D12DescriptorHeap,
    quad: FSimpleElementBuffers,
}

struct FVertexStream {
    resource: ID3D12Resource,
    bytes: u32,
    vertices: Vec<FGBufferVertex>,
}

struct FSection {
    first: u32,
    count: u32,
    textures: [Option<std::sync::Arc<shader_resource_view::FD3D12ShaderResourceView>>; 2],
}

struct FPassView {
    sections: Vec<FSection>,
    rect: [u32; 4],
    channel: EGBufferChannel,
    transform: [[f32; 4]; 4],
}

impl FVertexStream {
    const STRIDE: u32 = 80;

    /// Store position and three independent float4 interpolants in a shared vertex stream.
    fn new(rhi: &FD3D12DynamicRHI, vertices: &[FGBufferVertex]) -> Result<Self, String> {
        let bytes = u32::try_from(vertices.len())
            .ok()
            .and_then(|n| n.checked_mul(Self::STRIDE))
            .ok_or("GBuffer vertex buffer exceeds D3D12 limits")?;
        if bytes == 0 || !vertices.len().is_multiple_of(3) {
            return Err("Invalid GBuffer triangle count".into());
        }
        let mut data = Vec::with_capacity(bytes as usize);
        for v in vertices {
            let normal = v.normal.map(|x| x * 0.5 + 0.5);
            for x in v
                .position
                .into_iter()
                .chain([1.])
                .chain(normal)
                .chain([0.])
                .chain(v.properties)
                .chain(v.base_color)
                .chain([1.])
                .chain(v.coordinates.into_iter().flatten())
            {
                if !x.is_finite() {
                    return Err("Non-finite GBuffer attribute".into());
                }
                data.extend_from_slice(&x.to_le_bytes());
            }
        }
        let resource = rhi
            .buffer(data.len(), D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate GBuffer vertices: {e}"))?;
        FD3D12DynamicRHI::upload(&resource, &data, std::slice::from_ref(&(0..data.len())))
            .map_err(|e| format!("Upload GBuffer vertices: {e}"))?;
        Ok(Self {
            resource,
            bytes,
            vertices: vertices.to_vec(),
        })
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
            materials: Default::default(),
            scalar,
            resolve,
            shared: None,
            textures: None,
            stream: None,
            view: None,
        })
    }

    /// Reuse geometry across channel changes and recreate surfaces only on a resize.
    pub(super) fn prepare(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        request: Option<&FRHIBasePass>,
    ) -> Result<(), String> {
        self.view = None;
        self.materials.trim();
        let Some(pass) = request else {
            self.stream = None;
            self.textures = None;
            return Ok(());
        };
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
        if self
            .textures
            .as_ref()
            .is_none_or(|t| t.color.sizes != [w, h])
        {
            self.textures = Some(
                FSceneTextures::new(rhi, [w, h]).map_err(|e| format!("GBuffer allocation: {e}"))?,
            );
        }
        if self
            .stream
            .as_ref()
            .is_none_or(|s| s.vertices != pass.vertices)
        {
            self.stream = Some(
                FVertexStream::new(rhi, &pass.vertices)
                    .map_err(|e| format!("GBuffer vertex stream: {e}"))?,
            );
        }
        let sections = self
            .prepare_sections(rhi, pass)
            .map_err(|e| format!("Bind GBuffer sections: {e}"))?;
        self.view = Some(FPassView {
            sections,
            rect: pass.rect,
            transform: pass.transform,
            channel: pass.channel,
        });
        Ok(())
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
            sections.push(FSection {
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
        self.view.is_some()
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
        list: &ID3D12GraphicsCommandList,
        view: &FPassView,
        attachment: usize,
        white: &ID3D12DescriptorHeap,
    ) {
        let heap = |section: &FSection| {
            let source = match attachment {
                1 => section.textures[0].as_ref(),
                2 => section.textures[1].as_ref(),
                _ => None,
            };
            source.map_or_else(|| white.clone(), |s| s.heap.clone())
        };
        let mut cursor = 0;
        while let Some(section) = view.sections.get(cursor) {
            let binding = heap(section);
            let mut count = section.count;
            cursor += 1;
            while let Some(next) = view.sections.get(cursor) {
                if heap(next) != binding {
                    break;
                }
                count += next.count;
                cursor += 1;
            }
            #[allow(unsafe_code)]
            // SAFETY: Verified contiguous vertex ranges and retained heaps survive the submission fence.
            unsafe {
                list.SetDescriptorHeaps(&[Some(binding.clone())]);
                list.SetGraphicsRootDescriptorTable(
                    1,
                    binding.GetGPUDescriptorHandleForHeapStart(),
                );
                list.DrawInstanced(count, 1, section.first, 0);
            }
        }
    }

    /// Rasterize only the requested attachment and resolve its selected channel to display color.
    pub(super) fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
    ) -> Result<([u32; 6], u64), String> {
        let view = self.view.as_ref().ok_or("GBuffer view missing")?;
        let textures = self.textures.as_ref().ok_or("GBuffer targets missing")?;
        let stream = self.stream.as_ref().ok_or("GBuffer geometry missing")?;
        let shared = self.shared.as_ref().ok_or("GBuffer material missing")?;
        #[allow(unsafe_code)]
        // SAFETY: The descriptor heap, root and live white material survive the frame fence.
        unsafe {
            list.SetGraphicsRootSignature(&self.geometry_root);
        }
        stream.bind(list);
        Self::constants(list, &view.transform, None);
        {
            let i = view.channel.attachment();
            let pso = &self.geometry[i];
            textures.bind(list, i);
            #[allow(unsafe_code)]
            // SAFETY: This pipeline's output format matches the current attachment.
            unsafe {
                list.SetPipelineState(pso);
            }
            Self::draw_sections(list, view, i, &shared.srv);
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
                    _ => 2,
                };
                textures.bind(list, 3);
                #[allow(unsafe_code)]
                // SAFETY: The scalar conversion binds the dedicated sRGB render target.
                unsafe {
                    list.SetPipelineState(&self.scalar);
                }
                Self::constants(list, &identity, Some(component));
                textures.sample(list, 1, &shared.quad);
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
        let [l, t, w, h] = view.rect;
        Ok(([l, t, w, h, w, h], textures.color.address()))
    }
}
