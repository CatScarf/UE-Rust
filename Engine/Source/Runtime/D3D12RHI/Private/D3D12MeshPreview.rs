use super::{simple::FSimpleElementBuffers, *};
use rhi::{ERHIMeshBlend, FRHIMeshPreview};
use std::sync::Arc;

struct FPreviewDepth {
    size: (u32, u32),
    _depth: ID3D12Resource,
    dsv: ID3D12DescriptorHeap,
}

impl FPreviewDepth {
    /// Match the swap chain dimensions for direct depth-tested drawing into the Slate window.
    fn new(device: &ID3D12Device, size: (u32, u32)) -> Result<Self, String> {
        let depth = hit_proxy::FSelectionTargets::depth(device, [size.0, size.1])
            .map_err(|e| format!("Mesh preview depth: {e}"))?;
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
            NumDescriptors: 1,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: The single typed depth target and its DSV remain owned by this frame resource.
        let dsv = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Mesh preview DSV: {e}"))?;
            device.CreateDepthStencilView(&depth, None, heap.GetCPUDescriptorHandleForHeapStart());
            heap
        };
        Ok(Self {
            size,
            _depth: depth,
            dsv,
        })
    }
}

struct FResidentSection {
    source: std::sync::Weak<rhi::FRHIMeshTexture>,
    resource: Arc<preview::FResidentImage>,
}

pub(super) struct FMeshPreview {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    masked: Option<ID3D12PipelineState>,
    additive: Option<ID3D12PipelineState>,
    depth_only: ID3D12PipelineState,
    occluders: Option<FSimpleElementBuffers>,
    white: Option<(FD3D12Texture, ID3D12DescriptorHeap)>,
    depth: Option<FPreviewDepth>,
    mesh: Option<FSimpleElementBuffers>,
    frame: Option<FRHIMeshPreview>,
    scratch: Vec<u8>,
    textures: Vec<Option<Arc<preview::FResidentImage>>>,
    resident: Vec<FResidentSection>,
}

impl FMeshPreview {
    /// Bind native SimpleElement stages with a writable reversed depth attachment.
    pub(super) fn new(
        device: &ID3D12Device,
        vertex: &[u8],
        pixel: &[u8],
        masked: Option<&[u8]>,
    ) -> Result<Self, String> {
        let root = FSimpleElementBuffers::sampled_signature(device, true, true)
            .map_err(|e| format!("Mesh signature: {e}"))?;
        let elements = FSimpleElementBuffers::layout();
        let create = |mask, pixel: &[u8], additive: bool| {
            FD3D12DynamicRHI::graphics_pipeline(device, &root, vertex, pixel, |desc| {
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
                if additive {
                    desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
                    target.BlendEnable = TRUE;
                    target.SrcBlend = D3D12_BLEND_SRC_ALPHA;
                    target.DestBlend = D3D12_BLEND_ONE;
                    target.BlendOp = D3D12_BLEND_OP_ADD;
                    target.SrcBlendAlpha = D3D12_BLEND_ZERO;
                    target.DestBlendAlpha = D3D12_BLEND_ONE;
                    target.BlendOpAlpha = D3D12_BLEND_OP_ADD;
                }
            })
        };
        let depth_only =
            create(0, pixel, false).map_err(|e| format!("Mesh depth pipeline: {e}"))?;
        let pipeline =
            create(7, pixel, false).map_err(|e| format!("Mesh preview pipeline: {e}"))?;
        Ok(Self {
            root: root.clone(),
            pipeline,
            additive: masked
                .map(|ps| create(7, ps, true))
                .transpose()
                .map_err(|e| format!("Additive sprite PSO: {e}"))?,
            masked: masked
                .map(|ps| create(7, ps, false))
                .transpose()
                .map_err(|e| format!("Masked element PSO: {e}"))?,
            depth_only,
            occluders: None,
            white: None,
            depth: None,
            mesh: None,
            frame: None,
            scratch: Vec::new(),
            textures: Vec::new(),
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

    /// Share texture uploads among sections referring to the same material.
    fn upload_sections(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        frame: &FRHIMeshPreview,
    ) -> Result<Vec<Option<Arc<preview::FResidentImage>>>, String> {
        self.resident
            .retain(|entry| entry.source.strong_count() != 0);
        let mut result = Vec::with_capacity(frame.sections.len());
        for (i, section) in frame.sections.iter().enumerate() {
            let Some(texture) = &section.texture else {
                result.push(None);
                continue;
            };
            let source = Arc::downgrade(texture);
            if let Some(entry) = self
                .resident
                .iter()
                .find(|entry| entry.source.ptr_eq(&source))
            {
                result.push(Some(entry.resource.clone()));
                continue;
            }
            let resource = Arc::new(
                preview::FResidentImage::material(rhi, texture)
                    .map_err(|e| format!("Material section {i}: {e}"))?,
            );
            self.resident.push(FResidentSection {
                source,
                resource: resource.clone(),
            });
            result.push(Some(resource));
        }
        Ok(result)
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
            self.resident
                .retain(|entry| entry.source.strong_count() != 0);
            self.mesh = None;
            self.occluders = None;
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
                self.upload_sections(rhi, &frame)
                    .map_err(|e| format!("Mesh materials: {e}"))?,
            )
        };
        if let Some(depth) = &frame.scene_depth {
            if !depth.indices.len().is_multiple_of(3)
                || depth
                    .transform
                    .as_flattened()
                    .iter()
                    .any(|v| !v.is_finite())
            {
                return Err("Invalid scene depth geometry".into());
            }
            let same = self
                .frame
                .as_ref()
                .and_then(|f| f.scene_depth.as_ref())
                .is_some_and(|old| {
                    Arc::ptr_eq(&old.indices, &depth.indices)
                        && Arc::ptr_eq(&old.vertices, &depth.vertices)
                });
            if !same || self.occluders.is_none() {
                self.occluders = Some(
                    FSimpleElementBuffers::new(rhi, &depth.vertices, &depth.indices)
                        .map_err(|e| format!("Depth geometry: {e}"))?,
                );
            }
        } else {
            self.occluders = None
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
        Ok(())
    }

    /// Restrict the mesh pass to the visible pieces of the editor viewport.
    pub(super) fn draw(&self, list: &ID3D12GraphicsCommandList, heap: &ID3D12DescriptorHeap) {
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
            if let (Some(geometry), Some(scene)) = (&self.occluders, &frame.scene_depth) {
                list.SetPipelineState(&self.depth_only);
                list.SetGraphicsRoot32BitConstants(0, 16, scene.transform.as_ptr().cast(), 0);
                list.SetGraphicsRoot32BitConstants(0, 16, scene.transform.as_ptr().cast(), 16);
                list.RSSetScissorRects(&[RECT {
                    left: x.max(0),
                    top: y.max(0),
                    right: u.min(depth.size.0 as i32),
                    bottom: v.min(depth.size.1 as i32),
                }]);
                geometry.draw(list);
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
                for (section, texture) in frame.sections.iter().zip(&self.textures) {
                    let heap = texture.as_ref().map_or(srv, |image| &image.srv);
                    list.SetDescriptorHeaps(&[Some(heap.clone())]);
                    list.SetGraphicsRootDescriptorTable(
                        1,
                        heap.GetGPUDescriptorHandleForHeapStart(),
                    );
                    let state = match section.blend {
                        ERHIMeshBlend::Opaque => None,
                        ERHIMeshBlend::Masked(clip) => {
                            self.masked.as_ref().map(|ps| (ps, clip, 1.))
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
            }
        }
    }
}
