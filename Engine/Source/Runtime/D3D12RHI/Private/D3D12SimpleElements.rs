use super::*;

pub(super) struct FSimpleElementBuffers {
    vertices: ID3D12Resource,
    indices: ID3D12Resource,
    vertex_size: u32,
    index_size: u32,
}

impl FSimpleElementBuffers {
    /// Bind two eye matrices and a pixel-visible coverage texture with a static sampler.
    pub(super) fn signature(
        device: &ID3D12Device,
        pixel_constants: bool,
    ) -> Result<ID3D12RootSignature, String> {
        Self::sampled_signature(device, pixel_constants, false)
            .map_err(|e| format!("Point sampler: {e}"))
    }

    /// Select wrapped trilinear filtering for mesh UVs without changing Slate preview sampling.
    pub(super) fn sampled_signature(
        device: &ID3D12Device,
        pixel_constants: bool,
        wrap: bool,
    ) -> Result<ID3D12RootSignature, String> {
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
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        Num32BitValues: 20,
                        ..Default::default()
                    },
                },
            },
        ];
        let address = if wrap {
            D3D12_TEXTURE_ADDRESS_MODE_WRAP
        } else {
            D3D12_TEXTURE_ADDRESS_MODE_CLAMP
        };
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: if wrap {
                D3D12_FILTER_MIN_MAG_MIP_LINEAR
            } else {
                D3D12_FILTER_MIN_MAG_MIP_POINT
            },
            AddressU: address,
            AddressV: address,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D12_COMPARISON_FUNC_ALWAYS,
            MaxLOD: f32::MAX,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: if pixel_constants { 3 } else { 2 },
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
        .map_err(|e| format!("Serialize simple element root: {e}"))?;
        let blob = blob.ok_or("Missing simple element signature")?;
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
        .map_err(|e| format!("Create simple element signature: {e}"))
    }

    /// Match the high and low position streams, UVs, color and editor identifier.
    pub(super) fn layout() -> [D3D12_INPUT_ELEMENT_DESC; 5] {
        let attr = |index, format, offset| D3D12_INPUT_ELEMENT_DESC {
            SemanticName: windows::core::s!("ATTRIBUTE"),
            SemanticIndex: index,
            Format: format,
            AlignedByteOffset: offset,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            ..Default::default()
        };
        [
            attr(0, DXGI_FORMAT_R32G32B32A32_FLOAT, 0),
            attr(1, DXGI_FORMAT_R32G32B32A32_FLOAT, 16),
            attr(2, DXGI_FORMAT_R32G32_FLOAT, 32),
            attr(3, DXGI_FORMAT_R8G8B8A8_UNORM, 40),
            attr(4, DXGI_FORMAT_R8G8B8A8_UNORM, 44),
        ]
    }
}
impl FSimpleElementBuffers {
    const STRIDE: u32 = 48;

    /// Pack positions, UVs, display colors and hit proxies into the SimpleElement layout.
    fn encode(points: &[rhi::FSimpleElementVertex], vertices: &mut Vec<u8>) {
        vertices.clear();
        vertices.reserve(points.len() * Self::STRIDE as usize);
        for v in points {
            for f in v
                .position
                .into_iter()
                .chain([1., 0., 0., 0., 0.])
                .chain(v.uv)
            {
                vertices.extend_from_slice(&f.to_le_bytes());
            }
            vertices.extend_from_slice(&v.color);
            vertices.extend_from_slice(&v.id);
        }
    }

    /// Rewrite a retired upload stream without replacing the index buffer or its view.
    pub(super) fn update_vertices(
        &mut self,
        points: &[rhi::FSimpleElementVertex],
        scratch: &mut Vec<u8>,
    ) -> Result<(), String> {
        if points.len() != (self.vertex_size / Self::STRIDE) as usize {
            return Err("Vertex stream size changed".into());
        }
        Self::encode(points, scratch);
        FD3D12DynamicRHI::upload(
            &self.vertices,
            scratch,
            std::slice::from_ref(&(0..scratch.len())),
        )
        .map_err(|e| format!("Update vertex data: {e}"))
    }

    /// Serialize a tightly packed simple element vertex stream and 32-bit triangle indices.
    pub(super) fn new(
        rhi: &FD3D12DynamicRHI,
        points: &[rhi::FSimpleElementVertex],
        triangles: &[u32],
    ) -> Result<Self, String> {
        if triangles.iter().any(|&i| i as usize >= points.len())
            || points.is_empty()
            || triangles.is_empty()
        {
            return Err("Invalid simple element streams".into());
        }
        let size = |count: usize, stride: u32| {
            u32::try_from(count)
                .ok()
                .and_then(|v| v.checked_mul(stride))
                .ok_or("Simple element stream exceeds D3D12 view size")
        };
        let vertex_size =
            size(points.len(), Self::STRIDE).map_err(|e| format!("Vertex count: {e}"))?;
        let index_size = size(triangles.len(), 4).map_err(|e| format!("Index count: {e}"))?;
        let mut vertices = Vec::new();
        Self::encode(points, &mut vertices);
        let mut indices = Vec::with_capacity(index_size as usize);
        for i in triangles {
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
            vertices: upload(&vertices).map_err(|e| format!("Simple element vertices: {e}"))?,
            indices: upload(&indices).map_err(|e| format!("Simple element indices: {e}"))?,
            vertex_size,
            index_size,
        })
    }

    /// Issue a single indexed draw for all visible mesh proxies.
    pub(super) fn draw(&self, list: &ID3D12GraphicsCommandList) {
        self.draw_section(list, 0, self.index_size / 4)
    }

    /// Bind shared streams and submit a validated material section.
    pub(super) fn draw_section(&self, list: &ID3D12GraphicsCommandList, first: u32, count: u32) {
        debug_assert!(first <= self.index_size / 4 && count <= self.index_size / 4 - first);
        #[allow(unsafe_code)]
        // SAFETY: Both GPU virtual address ranges are exact and the stream builder checked every index.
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
            list.DrawIndexedInstanced(count, 1, first, 0, 0);
        }
    }
}
