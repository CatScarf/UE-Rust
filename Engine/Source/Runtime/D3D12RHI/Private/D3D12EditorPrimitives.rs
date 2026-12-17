use super::simple::FSimpleElementBuffers;
use super::*;

struct FEditorSamplePipeline {
    samples: u32,
    populate: ID3D12PipelineState,
    geometry: ID3D12PipelineState,
}

struct FEditorMSAATargets {
    extent: [u32; 2],
    samples: u32,
    color: ID3D12Resource,
    depth: ID3D12Resource,
    rtv: ID3D12DescriptorHeap,
    dsv: ID3D12DescriptorHeap,
    depth_srv: ID3D12DescriptorHeap,
}

impl FEditorMSAATargets {
    /// Check sample support independently for coverage and reversed depth.
    fn supports(device: &ID3D12Device, samples: u32, format: DXGI_FORMAT) -> Result<bool, String> {
        let mut query = D3D12_FEATURE_DATA_MULTISAMPLE_QUALITY_LEVELS {
            Format: format,
            SampleCount: samples,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: The writable query and its exact size match the requested feature.
        unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_MULTISAMPLE_QUALITY_LEVELS,
                std::ptr::from_mut(&mut query).cast(),
                std::mem::size_of_val(&query) as u32,
            )
        }
        .map_err(|e| format!("Check {samples}x editor format {format:?}: {e}"))?;
        Ok(query.NumQualityLevels > 0)
    }

    /// Allocate a single multisampled subresource with matching attachment state.
    fn attachment(
        device: &ID3D12Device,
        [width, height]: [u32; 2],
        samples: u32,
        depth: bool,
    ) -> Result<ID3D12Resource, String> {
        let (format, flags, state) = if depth {
            (
                DXGI_FORMAT_R32_TYPELESS,
                D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
                D3D12_RESOURCE_STATE_DEPTH_WRITE,
            )
        } else {
            (
                DXGI_FORMAT_R8G8B8A8_UNORM,
                D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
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
            Width: width.into(),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: samples,
                Quality: 0,
            },
            Flags: flags,
            ..Default::default()
        };
        let mut image = None;
        #[allow(unsafe_code)]
        // SAFETY: The device supports this format and count, and owns the returned texture.
        unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                state,
                None,
                &mut image,
            )
        }
        .map_err(|e| format!("Allocate {samples}x editor texture {format:?}: {e}"))?;
        image.ok_or_else(|| format!("Missing editor texture {format:?}"))
    }

    /// Keep both attachment descriptors alive with the allocation.
    fn new(device: &ID3D12Device, extent: [u32; 2], samples: u32) -> Result<Self, String> {
        if extent.iter().any(|n| !(1..=16384).contains(n)) {
            return Err(format!("Invalid editor target extent {extent:?}"));
        }
        let color = Self::attachment(device, extent, samples, false)
            .map_err(|e| format!("Editor color: {e}"))?;
        let depth = Self::attachment(device, extent, samples, true)
            .map_err(|e| format!("Editor depth: {e}"))?;
        let heap = |kind, flags| D3D12_DESCRIPTOR_HEAP_DESC {
            Type: kind,
            NumDescriptors: 1,
            Flags: flags,
            ..Default::default()
        };
        let dsv_desc = D3D12_DEPTH_STENCIL_VIEW_DESC {
            Format: DXGI_FORMAT_D32_FLOAT,
            ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2DMS,
            ..Default::default()
        };
        let srv_desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R32_FLOAT,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2DMS,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: Explicit typed DSV/SRV descriptors match the 2DMS color and depth resources.
        let (rtv, dsv, depth_srv) = unsafe {
            let rtv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&heap(
                    D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                    D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
                ))
                .map_err(|e| format!("Create editor RTV heap: {e}"))?;
            let dsv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&heap(
                    D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
                    D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
                ))
                .map_err(|e| format!("Create editor DSV heap: {e}"))?;
            let depth_srv: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&heap(
                    D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                ))
                .map_err(|e| format!("Create editor depth SRV heap: {e}"))?;
            device.CreateRenderTargetView(&color, None, rtv.GetCPUDescriptorHandleForHeapStart());
            device.CreateDepthStencilView(
                &depth,
                Some(&dsv_desc),
                dsv.GetCPUDescriptorHandleForHeapStart(),
            );
            device.CreateShaderResourceView(
                &depth,
                Some(&srv_desc),
                depth_srv.GetCPUDescriptorHandleForHeapStart(),
            );
            (rtv, dsv, depth_srv)
        };
        Ok(Self {
            extent,
            samples,
            color,
            depth,
            rtv,
            dsv,
            depth_srv,
        })
    }

    /// Seed each sample from the corresponding opaque pixel without modifying scene depth.
    fn populate(
        &self,
        list: &ID3D12GraphicsCommandList,
        textures: &render_target::FSceneTextures,
        root: &ID3D12RootSignature,
        pipeline: &ID3D12PipelineState,
    ) {
        let [w, h] = self.extent.map(|v| v as f32);
        let (iw, ih) = (w.recip(), h.recip());
        let parameters = [
            [0., 0., iw, ih],
            [w, h, iw, ih],
            [0.5 * iw, 0.5 * ih, (w - 0.5) * iw, (h - 0.5) * ih],
        ];
        let view = D3D12_VIEWPORT {
            Width: w,
            Height: h,
            MaxDepth: 1.,
            ..Default::default()
        };
        let scissor = RECT {
            right: w as i32,
            bottom: h as i32,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: Both attachments match the PSO and the shader reads twelve scalar constants.
        unsafe {
            let color = self.rtv.GetCPUDescriptorHandleForHeapStart();
            let depth = self.dsv.GetCPUDescriptorHandleForHeapStart();
            list.SetGraphicsRootSignature(root);
            list.SetPipelineState(pipeline);
            list.SetGraphicsRoot32BitConstants(0, 12, parameters.as_ptr().cast(), 0);
            textures.bind_editor_depth(list);
            list.RSSetViewports(&[view]);
            list.RSSetScissorRects(&[scissor]);
            list.OMSetRenderTargets(1, Some(&color), false, Some(&depth));
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.DrawInstanced(3, 1, 0, 0);
        }
    }

    /// Resolve premultiplied coverage into the single-sample editor plane.
    fn resolve(&self, list: &ID3D12GraphicsCommandList, destination: &ID3D12Resource) {
        let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let src = D3D12_RESOURCE_STATE_RESOLVE_SOURCE;
        let dst = D3D12_RESOURCE_STATE_RESOLVE_DEST;
        #[allow(unsafe_code)]
        // SAFETY: Both textures have matching extents and support the typed UNORM resolve.
        unsafe {
            list.OMSetRenderTargets(0, None, false, None);
            FD3D12DynamicRHI::transition(list, &self.color, rt, src);
            FD3D12DynamicRHI::transition(list, destination, rt, dst);
            list.ResolveSubresource(destination, 0, &self.color, 0, DXGI_FORMAT_R8G8B8A8_UNORM);
        }
        FD3D12DynamicRHI::transition(list, destination, dst, rt);
        FD3D12DynamicRHI::transition(list, &self.color, src, rt);
    }

    /// Resolve closest MSAA editor depth into the single-sample overlay occlusion map.
    fn resolve_depth(
        &self,
        list: &ID3D12GraphicsCommandList,
        textures: &render_target::FSceneTextures,
        root: &ID3D12RootSignature,
        pipeline: &ID3D12PipelineState,
    ) {
        let [w, h] = self.extent.map(|v| v as f32);
        let view = D3D12_VIEWPORT {
            Width: w,
            Height: h,
            MaxDepth: 1.,
            ..Default::default()
        };
        let scissor = RECT {
            right: w as i32,
            bottom: h as i32,
            ..Default::default()
        };
        let dw = D3D12_RESOURCE_STATE_DEPTH_WRITE;
        let ps = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        let cs = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
        FD3D12DynamicRHI::transition(list, &self.depth, dw, ps);
        FD3D12DynamicRHI::transition(list, &textures.editor_depth, cs, rt);
        #[allow(unsafe_code)]
        // SAFETY: Both heaps and descriptors match the depth resolve root signature and RTV format.
        unsafe {
            let target = textures.editor_depth_target();
            list.SetGraphicsRootSignature(root);
            list.SetPipelineState(pipeline);
            list.SetDescriptorHeaps(&[Some(self.depth_srv.clone())]);
            list.SetGraphicsRootDescriptorTable(
                1,
                self.depth_srv.GetGPUDescriptorHandleForHeapStart(),
            );
            list.RSSetViewports(&[view]);
            list.RSSetScissorRects(&[scissor]);
            list.OMSetRenderTargets(1, Some(&target), false, None);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.DrawInstanced(3, 1, 0, 0);
            list.OMSetRenderTargets(0, None, false, None);
        }
        FD3D12DynamicRHI::transition(list, &textures.editor_depth, rt, cs);
        FD3D12DynamicRHI::transition(list, &self.depth, ps, dw);
    }
}

pub(super) struct FEditorPrimitives {
    pipelines: Vec<FEditorSamplePipeline>,
    depth_root: Option<ID3D12RootSignature>,
    resolve_depth: Option<ID3D12PipelineState>,
    targets: Option<FEditorMSAATargets>,
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    buffers: Option<FSimpleElementBuffers>,
    vertices: Vec<rhi::FSimpleElementVertex>,
    scratch: Vec<u8>,
    pub(super) changed: bool,
}

impl FEditorPrimitives {
    /// Use the native simple-element ID interpolant for constant display colors.
    pub(super) fn new(
        device: &ID3D12Device,
        vs: &[u8],
        ps: &[u8],
        screen: Option<&render_core::shader::FFXAAShaderMap>,
    ) -> Result<Self, String> {
        let root = FSimpleElementBuffers::signature(device, false)
            .map_err(|e| format!("Editor primitive signature: {e}"))?;
        let ps = screen.map_or(ps, |shaders| shaders.editor_arrow.as_slice());
        let pipeline = Self::geometry(device, &root, vs, ps, 1)
            .map_err(|e| format!("Single-sample editor: {e}"))?;
        let mut pipelines = Vec::new();
        let (depth_root, resolve_depth) = if let Some(screen) = screen {
            #[allow(unsafe_code)]
            // SAFETY: The screen vertex object carries the depth population root signature.
            let depth_root: ID3D12RootSignature =
                unsafe { device.CreateRootSignature(0, &screen.vertex) }
                    .map_err(|e| format!("Editor depth root: {e}"))?;
            let resolve_depth = FD3D12DynamicRHI::graphics_pipeline(
                device,
                &depth_root,
                &screen.vertex,
                &screen.resolve_editor_depth,
                |desc| {
                    desc.SampleDesc.Count = 1;
                    desc.RTVFormats[0] = DXGI_FORMAT_R32_FLOAT;
                    desc.DepthStencilState.DepthEnable = FALSE;
                    desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
                },
            )
            .map_err(|e| format!("Editor depth resolve pipeline: {e}"))?;
            for samples in [2, 4, 8] {
                if !FEditorMSAATargets::supports(device, samples, DXGI_FORMAT_R8G8B8A8_UNORM)
                    .map_err(|e| format!("Editor coverage support: {e}"))?
                    || !FEditorMSAATargets::supports(device, samples, DXGI_FORMAT_D32_FLOAT)
                        .map_err(|e| format!("Editor depth support: {e}"))?
                {
                    continue;
                }
                let geometry = Self::geometry(device, &root, vs, ps, samples)
                    .map_err(|e| format!("Editor {samples}x geometry: {e}"))?;
                let populate = FD3D12DynamicRHI::graphics_pipeline(
                    device,
                    &depth_root,
                    &screen.vertex,
                    &screen.populate_depth,
                    |desc| {
                        desc.SampleDesc.Count = samples;
                        desc.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
                        desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
                        desc.DepthStencilState.DepthEnable = TRUE;
                        desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
                        desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_ALWAYS;
                    },
                )
                .map_err(|e| format!("Editor {samples}x depth population: {e}"))?;
                pipelines.push(FEditorSamplePipeline {
                    samples,
                    populate,
                    geometry,
                });
            }
            (Some(depth_root), Some(resolve_depth))
        } else {
            (None, None)
        };
        Ok(Self {
            root,
            pipelines,
            depth_root,
            resolve_depth,
            targets: None,
            pipeline,
            buffers: None,
            vertices: Vec::new(),
            scratch: Vec::new(),
            changed: false,
        })
    }

    /// Match depth writes to the ownership of the depth attachment.
    fn geometry(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        vs: &[u8],
        ps: &[u8],
        samples: u32,
    ) -> Result<ID3D12PipelineState, String> {
        let mut elements = FSimpleElementBuffers::layout();
        elements[3].Format = windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_SNORM;
        FD3D12DynamicRHI::graphics_pipeline(device, root, vs, ps, |desc| {
            desc.SampleDesc.Count = samples;
            desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
                pInputElementDescs: elements.as_ptr(),
                NumElements: elements.len() as u32,
            };
            desc.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
            desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
            desc.DepthStencilState.DepthEnable = TRUE;
            desc.DepthStencilState.DepthWriteMask = if samples > 1 {
                D3D12_DEPTH_WRITE_MASK_ALL
            } else {
                D3D12_DEPTH_WRITE_MASK_ZERO
            };
            desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_GREATER_EQUAL;
        })
        .map_err(|e| format!("Editor primitive pipeline: {e}"))
    }

    /// Select the highest supported sample count within the requested budget.
    pub(super) fn prepare_targets(
        &mut self,
        device: &ID3D12Device,
        extent: Option<[u32; 2]>,
        requested: u32,
    ) -> Result<(), String> {
        let supported = self.pipelines.iter().rev().find(|p| p.samples <= requested);
        let Some((extent, config)) = extent.zip(supported) else {
            self.targets = None;
            return Ok(());
        };
        if self
            .targets
            .as_ref()
            .is_none_or(|t| t.extent != extent || t.samples != config.samples)
        {
            self.targets = Some(
                FEditorMSAATargets::new(device, extent, config.samples)
                    .map_err(|e| format!("Prepare editor MSAA: {e}"))?,
            );
        }
        Ok(())
    }

    /// Render depth-tested editor geometry and resolve coverage for the authoring overlay.
    pub(super) fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        textures: &render_target::FSceneTextures,
        white: &ID3D12DescriptorHeap,
        matrix: &[[f32; 4]; 4],
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        if let Some(targets) = &self.targets {
            let root = self
                .depth_root
                .as_ref()
                .ok_or("Missing editor depth signature")?;
            let pipeline = self
                .pipelines
                .iter()
                .find(|p| p.samples == targets.samples)
                .ok_or("Missing editor sample pipeline")?;
            dump.begin("Scene/PopulateDepth", &["SceneDepth"]);
            targets.populate(list, textures, root, &pipeline.populate);
            dump.end();
            let resolve = self
                .resolve_depth
                .as_ref()
                .ok_or("Missing editor depth resolve pipeline")?;
            dump.begin("Scene/RenderViewEditorPrimitives", &["SceneDepth"]);
            self.draw(list, white, matrix, &pipeline.geometry);
            targets.resolve(list, &textures.images[3]);
            targets.resolve_depth(list, textures, root, resolve);
        } else {
            dump.begin("Scene/SimpleElements", &["SceneDepth"]);
            textures.bind_editor(list);
            self.draw(list, white, matrix, &self.pipeline);
            let cs = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
            let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
            FD3D12DynamicRHI::transition(list, &textures.editor_depth, cs, rt);
            #[allow(unsafe_code)]
            // SAFETY: The resolved editor depth attachment accepts the R32_FLOAT RTV clear.
            unsafe {
                list.ClearRenderTargetView(textures.editor_depth_target(), &[0.; 4], None);
            }
            FD3D12DynamicRHI::transition(list, &textures.editor_depth, rt, cs);
        }
        dump.end();
        Ok(())
    }
    /// Refresh translated positions only after the previous command list has retired.
    pub(super) fn prepare(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        next: &[rhi::FSimpleElementVertex],
    ) -> Result<(), String> {
        self.changed = self.vertices != next;
        if !self.changed {
            return Ok(());
        }
        if !next.len().is_multiple_of(3)
            || next
                .iter()
                .any(|v| v.position.iter().any(|n| !n.is_finite()))
        {
            return Err("Invalid editor triangle stream".into());
        }
        if !next.is_empty() {
            let count =
                u32::try_from(next.len()).map_err(|e| format!("Editor vertex count: {e}"))?;
            let indices: Vec<_> = (0..count).collect();
            if let Some(buffers) = self
                .buffers
                .as_mut()
                .filter(|b| b.fits(next.len(), indices.len()))
            {
                buffers
                    .stream(
                        next,
                        &indices,
                        true,
                        next.len() != self.vertices.len(),
                        &mut self.scratch,
                    )
                    .map_err(|e| format!("Update editor stream: {e}"))?;
            } else {
                self.buffers = Some(
                    FSimpleElementBuffers::new(rhi, next, &indices)
                        .map_err(|e| format!("Allocate editor stream: {e}"))?,
                );
            }
        }
        self.vertices.clear();
        self.vertices.extend_from_slice(next);
        Ok(())
    }

    /// Test against scene depth without changing depth or contributing to exposure.
    fn draw(
        &self,
        list: &ID3D12GraphicsCommandList,
        white: &ID3D12DescriptorHeap,
        matrix: &[[f32; 4]; 4],
        pipeline: &ID3D12PipelineState,
    ) {
        if self.vertices.is_empty() {
            return;
        }
        let Some(buffers) = &self.buffers else {
            return;
        };
        #[allow(unsafe_code)]
        // SAFETY: The root matches both mounted shaders and the retained coverage texture.
        unsafe {
            list.SetPipelineState(pipeline);
            list.SetGraphicsRootSignature(&self.root);
            list.SetGraphicsRoot32BitConstants(0, 16, matrix.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(0, 16, matrix.as_ptr().cast(), 16);
            list.SetDescriptorHeaps(&[Some(white.clone())]);
            list.SetGraphicsRootDescriptorTable(1, white.GetGPUDescriptorHandleForHeapStart());
        }
        buffers.draw(list);
    }
}
