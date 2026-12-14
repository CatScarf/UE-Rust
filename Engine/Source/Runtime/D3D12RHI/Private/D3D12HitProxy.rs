use super::*;
use rhi::FRHIHitProxyPass;

pub(super) struct FHitProxyPipeline {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    white: Option<FD3D12Texture>,
}

struct FSelectionTargets {
    color: ID3D12Resource,
    _depth: ID3D12Resource,
    rtv: ID3D12DescriptorHeap,
    dsv: ID3D12DescriptorHeap,
    srv: ID3D12DescriptorHeap,
    readback: ID3D12Resource,
    pitch: u32,
}

struct FSimpleElementBuffers {
    vertices: ID3D12Resource,
    indices: ID3D12Resource,
    vertex_size: u32,
    index_size: u32,
}

impl FHitProxyPipeline {
    /// Bind two eye matrices and a pixel-visible coverage texture with a static sampler.
    fn signature(device: &ID3D12Device) -> Result<ID3D12RootSignature, String> {
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: 1,
            ..Default::default()
        };
        let params = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                ShaderVisibility: D3D12_SHADER_VISIBILITY_VERTEX,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        Num32BitValues: 32,
                        ..Default::default()
                    },
                },
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: 1,
                        pDescriptorRanges: &range,
                    },
                },
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_POINT,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D12_COMPARISON_FUNC_ALWAYS,
            MaxLOD: f32::MAX,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT,
        };
        let mut blob = None;
        #[allow(unsafe_code)]
        // SAFETY: Parameters, range and static sampler are retained throughout serialization.
        unsafe {
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)
        }
        .map_err(|e| format!("Serialize hit proxy root: {e}"))?;
        let blob = blob.ok_or("Missing hit proxy signature")?;
        #[allow(unsafe_code)]
        // SAFETY: The serialized bytes are borrowed only while the owning blob is live.
        unsafe {
            device.CreateRootSignature(
                0,
                std::slice::from_raw_parts(
                    blob.GetBufferPointer().cast::<u8>(),
                    blob.GetBufferSize(),
                ),
            )
        }
        .map_err(|e| format!("Create hit proxy signature: {e}"))
    }

    /// Pair the mounted simple element shaders with the hardware reversed-Z test.
    pub(super) fn new(device: &ID3D12Device, code: &[Vec<u8>; 2]) -> Result<Self, String> {
        let root = Self::signature(device).map_err(|e| format!("Selection signature: {e}"))?;
        let attr = |index, format, offset| D3D12_INPUT_ELEMENT_DESC {
            SemanticName: windows::core::s!("ATTRIBUTE"),
            SemanticIndex: index,
            Format: format,
            AlignedByteOffset: offset,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            ..Default::default()
        };
        let elements = [
            attr(0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0),
            attr(1, DXGI_FORMAT_R32G32B32A32_FLOAT, 16),
            attr(2, DXGI_FORMAT_R32G32_FLOAT, 32),
            attr(3, DXGI_FORMAT_R8G8B8A8_UNORM, 40),
            attr(4, DXGI_FORMAT_R8G8B8A8_UNORM, 44),
        ];
        let pipeline =
            FD3D12DynamicRHI::graphics_pipeline(device, &root, &code[0], &code[1], |desc| {
                desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
                    pInputElementDescs: elements.as_ptr(),
                    NumElements: elements.len() as u32,
                };
                desc.DSVFormat = DXGI_FORMAT_D32_FLOAT;
                desc.DepthStencilState.DepthEnable = TRUE;
                desc.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
                desc.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_GREATER_EQUAL;
            })
            .map_err(|e| format!("Depth-tested simple elements: {e}"))?;
        Ok(Self {
            root,
            pipeline,
            white: None,
        })
    }

    /// Read back only the requested rectangle without touching presentation or scene history.
    pub(super) fn draw(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        pass: &FRHIHitProxyPass<'_>,
    ) -> Result<Vec<u8>, String> {
        pass.validate()
            .map_err(|e| format!("Validate hit proxies: {e}"))?;
        if self.white.is_none() {
            self.white = Some(
                rhi.create_texture_2d([1, 1], &[&[255; 4]])
                    .map_err(|e| format!("Opaque coverage texture: {e}"))?,
            );
        }
        let white = self
            .white
            .as_ref()
            .ok_or("Missing opaque selection coverage")?;
        let buffers = FSimpleElementBuffers::new(rhi, pass)
            .map_err(|e| format!("Simple element buffers: {e}"))?;
        let targets = FSelectionTargets::new(rhi, pass.extent, white)
            .map_err(|e| format!("Selection surfaces: {e}"))?;
        rhi.texture_commands(|list| {
            targets.begin(list, pass.extent);
            #[allow(unsafe_code)]
            // SAFETY: The signature and descriptors match the shaders and all objects survive the fence.
            unsafe {
                list.SetPipelineState(&self.pipeline);
                list.SetGraphicsRootSignature(&self.root);
                list.SetGraphicsRoot32BitConstants(0, 16, pass.transform.as_ptr().cast(), 0);
                list.SetGraphicsRoot32BitConstants(0, 16, pass.transform.as_ptr().cast(), 16);
                list.SetDescriptorHeaps(&[Some(targets.srv.clone())]);
                list.SetGraphicsRootDescriptorTable(
                    1,
                    targets.srv.GetGPUDescriptorHandleForHeapStart(),
                );
            }
            buffers.draw(list);
            FD3D12DynamicRHI::transition(
                list,
                &targets.color,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            );
            FD3D12DynamicRHI::copy(
                list,
                &targets.color,
                &targets.readback,
                pass.extent.into(),
                targets.pitch,
            );
        })
        .map_err(|e| format!("Submit selection: {e}"))?;
        FD3D12DynamicRHI::read_bgra(&targets.readback, pass.extent, targets.pitch)
            .map_err(|e| format!("Selection pixels: {e}"))
    }
}

impl FSimpleElementBuffers {
    const STRIDE: u32 = 48;

    /// Serialize a tightly packed simple element vertex stream and 32-bit triangle indices.
    fn new(rhi: &FD3D12DynamicRHI, pass: &FRHIHitProxyPass<'_>) -> Result<Self, String> {
        let size = |count: usize, stride: u32| {
            u32::try_from(count)
                .ok()
                .and_then(|v| v.checked_mul(stride))
                .ok_or("Selection stream exceeds D3D12 view size")
        };
        let vertex_size =
            size(pass.vertices.len(), Self::STRIDE).map_err(|e| format!("Vertex count: {e}"))?;
        let index_size = size(pass.indices.len(), 4).map_err(|e| format!("Index count: {e}"))?;
        let mut vertices = Vec::with_capacity(vertex_size as usize);
        for v in pass.vertices {
            for f in v
                .position
                .into_iter()
                .chain([1., 0., 0., 0., 0.])
                .chain(v.uv)
            {
                vertices.extend_from_slice(&f.to_le_bytes());
            }
            vertices.extend_from_slice(&[255; 4]);
            vertices.extend_from_slice(&v.id);
        }
        let mut indices = Vec::with_capacity(index_size as usize);
        for i in pass.indices {
            indices.extend_from_slice(&i.to_le_bytes())
        }
        let upload = |bytes: &[u8]| -> Result<ID3D12Resource, String> {
            let buffer = rhi
                .buffer(bytes.len(), D3D12_HEAP_TYPE_UPLOAD)
                .map_err(|e| format!("Allocate stream: {e}"))?;
            FD3D12DynamicRHI::upload(&buffer, bytes, std::slice::from_ref(&(0..bytes.len())))
                .map_err(|e| format!("Stage stream: {e}"))?;
            Ok(buffer)
        };
        Ok(Self {
            vertices: upload(&vertices).map_err(|e| format!("Selection vertices: {e}"))?,
            indices: upload(&indices).map_err(|e| format!("Selection indices: {e}"))?,
            vertex_size,
            index_size,
        })
    }

    /// Issue a single indexed draw for all visible mesh proxies.
    fn draw(&self, list: &ID3D12GraphicsCommandList) {
        #[allow(unsafe_code)]
        // SAFETY: Both GPU virtual address ranges are exact and the pass checked every index.
        unsafe {
            let vb = D3D12_VERTEX_BUFFER_VIEW {
                BufferLocation: self.vertices.GetGPUVirtualAddress(),
                SizeInBytes: self.vertex_size,
                StrideInBytes: Self::STRIDE,
            };
            let ib = D3D12_INDEX_BUFFER_VIEW {
                BufferLocation: self.indices.GetGPUVirtualAddress(),
                SizeInBytes: self.index_size,
                Format: DXGI_FORMAT_R32_UINT,
            };
            list.IASetVertexBuffers(0, Some(&[vb]));
            list.IASetIndexBuffer(Some(&ib));
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.DrawIndexedInstanced(self.index_size / 4, 1, 0, 0, 0);
        }
    }
}

impl FSelectionTargets {
    /// Create a matching single-sample D32 surface for the selection rectangle.
    fn depth(device: &ID3D12Device, [width, height]: [u32; 2]) -> Result<ID3D12Resource, String> {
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
            Format: DXGI_FORMAT_D32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
            ..Default::default()
        };
        let mut out = None;
        #[allow(unsafe_code)]
        // SAFETY: Extent validation precedes this allocation and both descriptors are live.
        unsafe {
            device.CreateCommittedResource(
                &props,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_DEPTH_WRITE,
                None,
                &mut out,
            )
        }
        .map_err(|e| format!("Create selection depth: {e}"))?;
        out.ok_or_else(|| "Missing selection depth".into())
    }

    /// Allocate transient descriptors and a pitch-aligned color readback.
    fn new(
        rhi: &FD3D12DynamicRHI,
        extent: [u32; 2],
        coverage: &FD3D12Texture,
    ) -> Result<Self, String> {
        let device = &rhi.device;
        let color = Presentation::offscreen(device, extent.into())
            .map_err(|e| format!("Selection target: {e}"))?
            .current()
            .map_err(|e| format!("Selection image: {e}"))?;
        let depth = Self::depth(device, extent).map_err(|e| format!("Selection depth: {e}"))?;
        let heap = |kind, flags| -> Result<ID3D12DescriptorHeap, String> {
            let desc = D3D12_DESCRIPTOR_HEAP_DESC {
                Type: kind,
                NumDescriptors: 1,
                Flags: flags,
                NodeMask: 0,
            };
            #[allow(unsafe_code)]
            // SAFETY: Only the shader resource heap is made shader-visible.
            unsafe { device.CreateDescriptorHeap(&desc) }
                .map_err(|e| format!("Selection heap: {e}"))
        };
        let rtv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
        )
        .map_err(|e| format!("Selection RTV: {e}"))?;
        let dsv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_DSV,
            D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
        )
        .map_err(|e| format!("Selection DSV: {e}"))?;
        let srv = heap(
            D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
        )
        .map_err(|e| format!("Coverage SRV: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: Each heap contains one matching descriptor and all three resources have typed formats.
        unsafe {
            device.CreateRenderTargetView(&color, None, rtv.GetCPUDescriptorHandleForHeapStart());
            device.CreateDepthStencilView(&depth, None, dsv.GetCPUDescriptorHandleForHeapStart());
            device.CreateShaderResourceView(
                &coverage.resource,
                None,
                srv.GetCPUDescriptorHandleForHeapStart(),
            );
        }
        let pitch = (extent[0] * 4).next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT);
        let readback = rhi
            .buffer((pitch * extent[1]) as usize, D3D12_HEAP_TYPE_READBACK)
            .map_err(|e| format!("Selection readback: {e}"))?;
        Ok(Self {
            color,
            _depth: depth,
            rtv,
            dsv,
            srv,
            readback,
            pitch,
        })
    }

    /// Clear identifier zero and the far depth before drawing the cropped projection.
    fn begin(&self, list: &ID3D12GraphicsCommandList, [w, h]: [u32; 2]) {
        FD3D12DynamicRHI::transition(
            list,
            &self.color,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        #[allow(unsafe_code)]
        // SAFETY: Surface lifetimes cover the list and viewport dimensions equal their extents.
        unsafe {
            let rtv = self.rtv.GetCPUDescriptorHandleForHeapStart();
            let dsv = self.dsv.GetCPUDescriptorHandleForHeapStart();
            list.OMSetRenderTargets(1, Some(&rtv), false, Some(&dsv));
            list.ClearRenderTargetView(rtv, &[0.; 4], None);
            list.ClearDepthStencilView(dsv, D3D12_CLEAR_FLAG_DEPTH, 0., 0, &[]);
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
}
