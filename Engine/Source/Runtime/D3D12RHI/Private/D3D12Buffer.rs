use super::*;

pub(super) struct FD3D12Buffer {
    upload: ID3D12Resource,
    pub(super) device: ID3D12Resource,
    capacity: usize,
    used: usize,
}

impl FD3D12DynamicRHI {
    /// Retain each upload and default heap pair independently across fenced frames.
    pub(super) fn stage_buffer(&mut self, index: usize, bytes: &[u8]) -> Result<(), String> {
        if self.uploads[index]
            .as_ref()
            .is_none_or(|b| b.capacity < bytes.len())
        {
            let capacity = bytes.len();
            let upload = self
                .buffer(capacity, D3D12_HEAP_TYPE_UPLOAD)
                .map_err(|e| format!("Allocate staging buffer: {e}"))?;
            let device = self
                .buffer(capacity, D3D12_HEAP_TYPE_DEFAULT)
                .map_err(|e| format!("Allocate device buffer: {e}"))?;
            self.uploads[index] = Some(FD3D12Buffer {
                upload,
                device,
                capacity,
                used: 0,
            });
        }
        let pair = self.uploads[index]
            .as_mut()
            .ok_or_else(|| format!("Missing upload pair {index}"))?;
        Self::upload(&pair.upload, bytes).map_err(|e| format!("Update staging buffer: {e}"))?;
        pair.used = bytes.len();
        Ok(())
    }
}

impl FD3D12Buffer {
    /// Copy the live prefix before shader reads and rely on buffer decay after queue execution.
    pub(super) fn copy_to_device(&self, list: &ID3D12GraphicsCommandList) {
        FD3D12DynamicRHI::transition(
            list,
            &self.device,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        #[allow(unsafe_code)]
        // SAFETY: Both fenced buffers cover the successfully staged prefix and remain alive through submission.
        unsafe {
            list.CopyBufferRegion(&self.device, 0, &self.upload, 0, self.used as u64);
        }
        FD3D12DynamicRHI::transition(
            list,
            &self.device,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE
                | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
    }
}
