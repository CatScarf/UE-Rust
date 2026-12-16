use super::*;
#[path = "D3D12UploadHeap.rs"]
mod heap;
pub(super) use heap::FUploadHeap;

struct FResidentTransfer {
    source: ID3D12Resource,
    bytes: usize,
}

impl FResidentTransfer {
    /// Move only surviving bytes between disjoint device allocations before applying CPU writes.
    fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        destination: &ID3D12Resource,
        dirty: &[std::ops::Range<usize>],
    ) {
        let mut cursor = 0;
        let mut copied = false;
        let mut preserve = |start: usize, end: usize| {
            if start >= end {
                return;
            }
            if !copied {
                FD3D12DynamicRHI::transition(
                    list,
                    &self.source,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                );
                copied = true;
            }
            #[allow(unsafe_code)]
            // SAFETY: The old fenced allocation and its larger successor both span the retained range.
            unsafe {
                list.CopyBufferRegion(
                    destination,
                    start as u64,
                    &self.source,
                    start as u64,
                    (end - start) as u64,
                );
            }
        };
        for write in dirty {
            preserve(cursor, write.start.min(self.bytes));
            cursor = write.end;
            if cursor >= self.bytes {
                break;
            }
        }
        preserve(cursor, self.bytes);
    }
}

pub(super) struct FD3D12Buffer {
    previous: Option<FResidentTransfer>,
    upload: ID3D12Resource,
    pub(super) device: ID3D12Resource,
    capacity: usize,
    shadow: Vec<u8>,
    spans: Vec<heap::FResidentSpan>,
    resident: bool,
    dirty: Vec<std::ops::Range<usize>>,
}

impl FD3D12DynamicRHI {
    /// Stage immutable geometry and texture tails directly from retained engine resources.
    pub(super) fn stage_scene(
        &mut self,
        headers: &[u8],
        layout: &rhi::FRHISceneLayout<'_>,
    ) -> Result<bool, String> {
        self.acquire_buffer(0, layout.byte_count())
            .map_err(|e| format!("Acquire scene upload: {e}"))?
            .write_scene(headers, layout)
            .map_err(|e| format!("Scene upload: {e}"))
    }

    /// Retain each upload and default heap pair independently across fenced frames.
    fn acquire_buffer(
        &mut self,
        index: usize,
        capacity: usize,
    ) -> Result<&mut FD3D12Buffer, String> {
        if self.uploads[index]
            .as_ref()
            .is_none_or(|b| b.capacity < capacity)
        {
            // Retain the unused tail of the final committed page for changes to the scene tables.
            let capacity = capacity
                .checked_next_multiple_of(D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT as usize)
                .ok_or_else(|| format!("Upload capacity overflow at {capacity}"))?;
            let upload = self
                .buffer(capacity, D3D12_HEAP_TYPE_UPLOAD)
                .map_err(|e| format!("Allocate staging buffer: {e}"))?;
            let device = self
                .buffer(capacity, D3D12_HEAP_TYPE_DEFAULT)
                .map_err(|e| format!("Allocate device buffer: {e}"))?;
            let mut replacement = FD3D12Buffer {
                upload,
                device,
                capacity,
                shadow: Vec::new(),
                spans: Vec::new(),
                resident: false,
                dirty: Vec::new(),
                previous: None,
            };
            if index == 0
                && let Some(old) = self.uploads[index]
                    .take()
                    .filter(|b| b.resident && b.previous.is_none())
            {
                replacement.inherit_scene(old);
            }
            self.uploads[index] = Some(replacement);
        }
        self.uploads[index]
            .as_mut()
            .ok_or_else(|| format!("Missing upload pair {index}"))
    }

    /// Update the dynamic UI stream by comparing pages against the fenced shadow.
    pub(super) fn stage_buffer(&mut self, index: usize, bytes: &[u8]) -> Result<bool, String> {
        self.acquire_buffer(index, bytes.len())
            .map_err(|e| format!("Acquire UI buffer: {e}"))?
            .stage(bytes)
            .map_err(|e| format!("Update staging buffer {index}: {e}"))
    }
}

impl FD3D12Buffer {
    /// Coalesce adjacent modified pages and invalidate the mirror until the submission fence completes.
    fn stage(&mut self, bytes: &[u8]) -> Result<bool, String> {
        const PAGE: usize = 4096;
        self.dirty.clear();
        if !self.resident {
            self.dirty.push(0..bytes.len());
        } else {
            for (i, block) in bytes.chunks(PAGE).enumerate() {
                let start = i * PAGE;
                let end = start + block.len();
                if self.shadow.get(start..end) == Some(block) {
                    continue;
                }
                if let Some(last) = self.dirty.last_mut()
                    && last.end == start
                {
                    last.end = end;
                } else {
                    self.dirty.push(start..end);
                }
            }
        }
        let unchanged = self.dirty.is_empty() && self.shadow.len() == bytes.len();
        self.shadow.truncate(bytes.len());
        if !self.dirty.is_empty() {
            self.resident = false;
            FD3D12DynamicRHI::upload(&self.upload, bytes, &self.dirty)
                .map_err(|e| format!("Write modified pages: {e}"))?;
            for range in &self.dirty {
                let split = range.end.min(self.shadow.len());
                self.shadow[range.start..split].copy_from_slice(&bytes[range.start..split]);
                self.shadow.extend_from_slice(&bytes[split..range.end]);
            }
        }
        Ok(unchanged)
    }

    /// Return the number of bytes recorded in this frame's copy commands.
    pub(super) fn transferred(&self) -> usize {
        self.dirty.iter().map(|r| r.len()).sum()
    }

    /// Permit reuse only when the direct queue has completed all pending copies.
    pub(super) fn complete(&mut self) {
        self.previous = None;
        self.resident = true;
        self.dirty.clear();
    }

    /// Identify which device state follows the pending upload.
    pub(super) fn has_writes(&self) -> bool {
        !self.dirty.is_empty() || self.previous.is_some()
    }

    /// Copy modified pages before shader reads and rely on buffer decay after queue execution.
    pub(super) fn copy_to_device(&self, list: &ID3D12GraphicsCommandList) {
        if !self.has_writes() {
            return;
        }
        FD3D12DynamicRHI::transition(
            list,
            &self.device,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        if let Some(previous) = &self.previous {
            previous.record(list, &self.device, &self.dirty);
        }
        #[allow(unsafe_code)]
        // SAFETY: Both fenced buffers cover all staged regions and remain alive through submission.
        unsafe {
            for range in &self.dirty {
                let offset = range.start as u64;
                list.CopyBufferRegion(
                    &self.device,
                    offset,
                    &self.upload,
                    offset,
                    range.len() as u64,
                );
            }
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
