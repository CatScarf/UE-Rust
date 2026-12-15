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

impl FD3D12UniformBuffer {
    /// Pack page cameras into one upload buffer with a 256-byte CBV boundary per page.
    pub(super) fn card_views(
        rhi: &FD3D12DynamicRHI,
        pages: &[rhi::FRHICardPage],
    ) -> Result<Self, String> {
        let stride = D3D12_CONSTANT_BUFFER_DATA_PLACEMENT_ALIGNMENT as usize;
        let size = pages
            .len()
            .checked_mul(stride)
            .ok_or("Card uniform size overflow")?;
        if size == 0 {
            return Err("No card views for upload".into());
        }
        let mut bytes = vec![0u8; size];
        for (page, slot) in pages.iter().zip(bytes.chunks_exact_mut(stride)) {
            if std::mem::size_of_val(&page.view) > slot.len() {
                return Err("Card camera exceeds uniform stride".into());
            }
            for (value, dst) in page
                .view
                .as_flattened()
                .iter()
                .zip(slot.as_chunks_mut::<4>().0)
            {
                if !value.is_finite() {
                    return Err(format!("Invalid camera for Lumen page {}", page.page_index));
                }
                dst.copy_from_slice(&value.to_le_bytes());
            }
        }
        let resource = rhi
            .buffer(size, D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate page cameras: {e}"))?;
        FD3D12DynamicRHI::upload_regions(&resource, &[(0, &bytes)])
            .map_err(|e| format!("Upload page cameras: {e}"))?;
        Ok(Self { resource })
    }

    /// Select the aligned pixel camera for this page in submission order.
    pub(super) fn bind_card(
        &self,
        list: &ID3D12GraphicsCommandList,
        index: usize,
    ) -> Result<(), String> {
        let offset = (index as u64)
            .checked_mul(u64::from(D3D12_CONSTANT_BUFFER_DATA_PLACEMENT_ALIGNMENT))
            .ok_or("Card camera offset overflow")?;
        #[allow(unsafe_code)]
        // SAFETY: The root CBV addresses one complete aligned record within the retained upload.
        unsafe {
            if offset >= self.resource.GetDesc().Width {
                return Err(format!("Invalid card camera index {index}"));
            }
            list.SetGraphicsRootConstantBufferView(
                2,
                self.resource.GetGPUVirtualAddress() + offset,
            );
        }
        Ok(())
    }
}
