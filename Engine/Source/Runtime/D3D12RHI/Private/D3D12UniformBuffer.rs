use super::*;

#[derive(Clone)]
pub(super) struct FD3D12UniformBuffer {
    resource: ID3D12Resource,
}

impl FD3D12UniformBuffer {
    /// Allocate a fence-retained root CBV with aligned storage for one material.
    pub(super) fn material(
        rhi: &FD3D12DynamicRHI,
        values: &[[f32; 4]],
    ) -> Result<Option<Self>, String> {
        if values.is_empty() {
            return Ok(None);
        }
        if values.len() > 4096 {
            return Err(format!("Material has {} uniform vectors", values.len()));
        }
        let mut bytes = Vec::with_capacity(values.len() * 16);
        for vector in values {
            for value in vector {
                if !value.is_finite() {
                    return Err("Invalid material constant".into());
                }
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        let size = bytes
            .len()
            .next_multiple_of(D3D12_CONSTANT_BUFFER_DATA_PLACEMENT_ALIGNMENT as usize);
        bytes.resize(size, 0);
        let resource = rhi
            .buffer(size, D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate material constants: {e}"))?;
        FD3D12DynamicRHI::upload_regions(&resource, &[(0, &bytes)])
            .map_err(|e| format!("Upload material constants: {e}"))?;
        Ok(Some(Self { resource }))
    }

    /// Bind the retained constant buffer at the pixel-stage material root descriptor.
    pub(super) fn bind(&self, list: &ID3D12GraphicsCommandList) {
        #[allow(unsafe_code)]
        // SAFETY: The aligned upload resource stays alive with the material through the submission fence.
        unsafe {
            list.SetGraphicsRootConstantBufferView(3, self.resource.GetGPUVirtualAddress());
        }
    }
}
