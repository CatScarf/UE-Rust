use super::*;
use rhi::{FGBufferVertex, FRHIIndexedGeometry};
use std::sync::Arc;

pub(super) struct FVertexStream {
    pub geometry: Arc<FRHIIndexedGeometry>,
    resource: ID3D12Resource,
    layout: FBufferLayout,
}

#[derive(Clone, Copy)]
struct FBufferLayout {
    vertex_bytes: u32,
    index_bytes: u32,
    extra_uv_offset: u32,
    extra_uv_bytes: u32,
    stride: u32,
    short: bool,
}

impl FBufferLayout {
    /// Select 16-bit indices when every referenced vertex fits in a word.
    fn new(source: &FRHIIndexedGeometry, deferred: bool) -> Result<Self, String> {
        if source.vertices.is_empty()
            || source.indices.is_empty()
            || !source.indices.len().is_multiple_of(3)
        {
            return Err("Empty or incomplete indexed geometry".into());
        }
        let stride = if deferred { 76 } else { 100 };
        let short = source.vertices.len() <= 65536;
        let vertex_bytes = u32::try_from(source.vertices.len())
            .ok()
            .and_then(|n| n.checked_mul(stride))
            .ok_or("Vertex range exceeds D3D12 limits")?;
        let index_bytes = u32::try_from(source.indices.len())
            .ok()
            .and_then(|n| n.checked_mul(if short { 2 } else { 4 }))
            .ok_or("Index range exceeds D3D12 limits")?;
        if let Some(&bad) = source
            .indices
            .iter()
            .find(|&&i| i as usize >= source.vertices.len())
        {
            return Err(format!(
                "Index {bad} exceeds {} vertices",
                source.vertices.len()
            ));
        }
        let (extra_uv_offset, extra_uv_bytes) = if source.extended_uvs.is_empty() {
            (0, 0)
        } else {
            if source.extended_uvs.len() != source.vertices.len() {
                return Err("Mismatched extended UV vertex stream length".into());
            }
            let end = vertex_bytes
                .checked_add(index_bytes)
                .and_then(|v| v.checked_add(15))
                .ok_or("Extended UV offset overflow")?;
            let bytes = u32::try_from(source.extended_uvs.len())
                .ok()
                .and_then(|n| n.checked_mul(48))
                .ok_or("Extended UV range exceeds D3D12 limits")?;
            (end & !15, bytes)
        };
        Ok(Self {
            vertex_bytes,
            index_bytes,
            extra_uv_offset,
            extra_uv_bytes,
            stride,
            short,
        })
    }

    /// Place the index view immediately after the aligned vertex range.
    fn bytes(self) -> usize {
        if self.extra_uv_bytes > 0 {
            self.extra_uv_offset as usize + self.extra_uv_bytes as usize
        } else {
            self.vertex_bytes as usize + self.index_bytes as usize
        }
    }
}

pub(super) struct FGeometryUpload {
    stream: Arc<FVertexStream>,
    staging: ID3D12Resource,
}

impl FGeometryUpload {
    /// Stage immutable data once and keep both allocations alive until the graphics fence.
    pub(super) fn new(
        rhi: &FD3D12DynamicRHI,
        geometry: Arc<FRHIIndexedGeometry>,
        deferred: bool,
    ) -> Result<Self, String> {
        let layout = FBufferLayout::new(&geometry, deferred)
            .map_err(|e| format!("Validate static draw: {e}"))?;
        let staging = rhi
            .buffer(layout.bytes(), D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate geometry staging: {e}"))?;
        let resource = rhi
            .buffer(layout.bytes(), D3D12_HEAP_TYPE_DEFAULT)
            .map_err(|e| format!("Allocate static geometry: {e}"))?;
        let stream = Arc::new(FVertexStream {
            geometry,
            resource,
            layout,
        });
        stream
            .write(&staging)
            .map_err(|e| format!("Stage vertex and index streams: {e}"))?;
        Ok(Self { stream, staging })
    }

    /// Share the immutable draw resource across compatible viewports.
    pub(super) fn stream(&self) -> Arc<FVertexStream> {
        self.stream.clone()
    }

    /// Account for the exact number of bytes copied by the GPU.
    pub(super) fn bytes(&self) -> usize {
        self.stream.layout.bytes()
    }

    /// Copy once before the first draw and promote both input assembler views together.
    pub(super) fn record(&self, list: &ID3D12GraphicsCommandList) {
        let target = &self.stream.resource;
        FD3D12DynamicRHI::transition(
            list,
            target,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        #[allow(unsafe_code)]
        // SAFETY: The staging and device buffers have the same layout and survive submission.
        unsafe {
            list.CopyBufferRegion(target, 0, &self.staging, 0, self.bytes() as u64);
        }
        FD3D12DynamicRHI::transition(
            list,
            target,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER | D3D12_RESOURCE_STATE_INDEX_BUFFER,
        );
    }
}

impl FVertexStream {
    /// Reject a stream prepared for a different input layout even if its source vertices match.
    pub(super) fn matches(&self, geometry: &Arc<FRHIIndexedGeometry>, deferred: bool) -> bool {
        (self.layout.stride == 76) == deferred
            && (Arc::ptr_eq(&self.geometry, geometry) || self.geometry == *geometry)
    }

    /// Pack the vertex attributes into the input layout consumed by the material vertex shader.
    fn pack(vertex: &FGBufferVertex) -> Option<[u32; 25]> {
        let [x, y, z] = vertex.position;
        let [nx, ny, nz] = vertex.normal.map(|v| v * 0.5 + 0.5);
        let [a, b, c, d] = vertex.properties;
        let [r, g, blue] = vertex.base_color;
        let [[u, v], [s, t]] = vertex.coordinates;
        let [eu0, ev0, eu1, ev1] = vertex.extra_uv;
        let floats = [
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
        ];
        if !floats.iter().all(|v| v.is_finite()) || !vertex.extra_uv.iter().all(|v| v.is_finite()) {
            return None;
        }
        let color = u32::from_le_bytes(vertex.vertex_color);
        Some([
            x.to_bits(),
            y.to_bits(),
            z.to_bits(),
            1.0f32.to_bits(),
            nx.to_bits(),
            ny.to_bits(),
            nz.to_bits(),
            (vertex.primitive as f32).to_bits(),
            a.to_bits(),
            b.to_bits(),
            c.to_bits(),
            d.to_bits(),
            r.to_bits(),
            g.to_bits(),
            blue.to_bits(),
            1.0f32.to_bits(),
            u.to_bits(),
            v.to_bits(),
            s.to_bits(),
            t.to_bits(),
            color,
            eu0.to_bits(),
            ev0.to_bits(),
            eu1.to_bits(),
            ev1.to_bits(),
        ])
    }

    /// Write packed attributes and indices to the mapped staging buffer.
    fn encode(&self, bytes: &mut [u8]) -> Result<(), String> {
        let (head, tail) = bytes
            .split_at_mut(self.layout.vertex_bytes as usize + self.layout.index_bytes as usize);
        let (vertices, indices) = head.split_at_mut(self.layout.vertex_bytes as usize);
        for (i, (vertex, dst)) in self
            .geometry
            .vertices
            .iter()
            .zip(vertices.chunks_exact_mut(self.layout.stride as usize))
            .enumerate()
        {
            let mut packed =
                Self::pack(vertex).ok_or_else(|| format!("Non-finite attribute at vertex {i}"))?;
            if self.layout.stride == 76 {
                packed.copy_within(18..25, 12);
            }
            for (chunk, value) in dst.as_chunks_mut::<4>().0.iter_mut().zip(packed) {
                chunk.copy_from_slice(&value.to_le_bytes());
            }
        }
        if self.layout.short {
            for (dst, &id) in indices
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(&self.geometry.indices)
            {
                dst.copy_from_slice(&(id as u16).to_le_bytes());
            }
        } else {
            for (dst, &id) in indices
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&self.geometry.indices)
            {
                dst.copy_from_slice(&id.to_le_bytes());
            }
        }
        self.encode_extended_uvs(tail)
    }

    /// Write optional extended UV channels into the trailing staging buffer region.
    fn encode_extended_uvs(&self, tail: &mut [u8]) -> Result<(), String> {
        if self.geometry.extended_uvs.is_empty() {
            return Ok(());
        }
        let offset = self.layout.extra_uv_offset as usize
            - (self.layout.vertex_bytes as usize + self.layout.index_bytes as usize);
        let dst_slice = &mut tail[offset..offset + self.layout.extra_uv_bytes as usize];
        for (i, (ext, dst)) in self
            .geometry
            .extended_uvs
            .iter()
            .zip(dst_slice.as_chunks_mut::<48>().0)
            .enumerate()
        {
            if !ext.as_flattened().iter().all(|v| v.is_finite()) {
                return Err(format!("Non-finite extended UV at vertex {i}"));
            }
            for (chunk, &value) in dst
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(ext.as_flattened())
            {
                chunk.copy_from_slice(&value.to_le_bytes());
            }
        }
        Ok(())
    }

    /// Map only a newly allocated upload buffer and always unmap after encoding.
    fn write(&self, staging: &ID3D12Resource) -> Result<(), String> {
        let mut address = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: The caller allocated the entire staging range from the validated layout.
        unsafe {
            staging
                .Map(0, Some(&D3D12_RANGE::default()), Some(&mut address))
                .map_err(|e| format!("Map static geometry: {e}"))?;
            let result = if address.is_null() {
                Err("Missing mapped geometry".into())
            } else {
                self.encode(std::slice::from_raw_parts_mut(
                    address.cast(),
                    self.layout.bytes(),
                ))
            };
            staging.Unmap(0, None);
            result
        }
    }

    /// Bind disjoint vertex and index views of one device-local allocation.
    pub(super) fn bind(&self, list: &ID3D12GraphicsCommandList) {
        let layout = self.layout;
        #[allow(unsafe_code)]
        // SAFETY: Both validated views refer to the allocation retained by this draw stream.
        unsafe {
            let base = self.resource.GetGPUVirtualAddress();
            let views = [
                D3D12_VERTEX_BUFFER_VIEW {
                    BufferLocation: base,
                    SizeInBytes: layout.vertex_bytes,
                    StrideInBytes: layout.stride,
                },
                D3D12_VERTEX_BUFFER_VIEW {
                    BufferLocation: base + u64::from(layout.extra_uv_offset),
                    SizeInBytes: layout.extra_uv_bytes,
                    StrideInBytes: 48,
                },
            ];
            let count = if layout.extra_uv_bytes > 0 { 2 } else { 1 };
            list.IASetVertexBuffers(0, Some(&views[..count]));
            list.IASetIndexBuffer(Some(&D3D12_INDEX_BUFFER_VIEW {
                BufferLocation: base + u64::from(layout.vertex_bytes),
                SizeInBytes: layout.index_bytes,
                Format: if layout.short {
                    DXGI_FORMAT_R16_UINT
                } else {
                    DXGI_FORMAT_R32_UINT
                },
            }));
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        }
    }
}
