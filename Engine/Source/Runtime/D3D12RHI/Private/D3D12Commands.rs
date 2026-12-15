use super::*;

impl FD3D12DynamicRHI {
    /// Transition the first subresource of a buffer or swap chain image.
    pub(super) fn transition(
        list: &ID3D12GraphicsCommandList,
        texture: &ID3D12Resource,
        from: D3D12_RESOURCE_STATES,
        to: D3D12_RESOURCE_STATES,
    ) {
        Self::transition_subresource(list, texture, 0, from, to);
    }

    /// Select a single mip without disturbing other texture views.
    pub(super) fn transition_subresource(
        list: &ID3D12GraphicsCommandList,
        texture: &ID3D12Resource,
        subresource: u32,
        from: D3D12_RESOURCE_STATES,
        to: D3D12_RESOURCE_STATES,
    ) {
        let barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: ManuallyDrop::new(Some(texture.clone())),
                    Subresource: subresource,
                    StateBefore: from,
                    StateAfter: to,
                }),
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: The active union arm is Transition and its COM clone is dropped exactly once after recording.
        unsafe {
            list.ResourceBarrier(std::slice::from_ref(&barrier));
            let transition = ManuallyDrop::into_inner(barrier.Anonymous.Transition);
            drop(ManuallyDrop::into_inner(transition.pResource));
        }
    }

    /// Copy a BGRA surface to a pitch-aligned readback buffer.
    pub(super) fn copy(
        list: &ID3D12GraphicsCommandList,
        texture: &ID3D12Resource,
        out: &ID3D12Resource,
        size: (u32, u32),
        pitch: u32,
    ) {
        Self::copy_format(list, texture, out, size, pitch, DXGI_FORMAT_B8G8R8A8_UNORM);
    }

    /// Copy a typed surface into a matching placed readback footprint.
    pub(super) fn copy_format(
        list: &ID3D12GraphicsCommandList,
        texture: &ID3D12Resource,
        out: &ID3D12Resource,
        size: (u32, u32),
        pitch: u32,
        format: DXGI_FORMAT,
    ) {
        let source = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(texture.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        let dest = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(out.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: format,
                        Width: size.0,
                        Height: size.1,
                        Depth: 1,
                        RowPitch: pitch,
                    },
                },
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: Both resources outlive submission and the allocated pitch covers every copied row.
        unsafe {
            list.CopyTextureRegion(&dest, 0, 0, 0, &source, None);
        }
        drop(ManuallyDrop::into_inner(source.pResource));
        drop(ManuallyDrop::into_inner(dest.pResource));
    }

    /// Wait on the GPU fence before any referenced resources are reused.
    pub(super) fn wait(&mut self) -> Result<(), String> {
        self.serial += 1;
        #[allow(unsafe_code)]
        // SAFETY: The fence and queue share the same device and the event remains open until completion.
        unsafe {
            self.queue
                .Signal(&self.fence, self.serial)
                .map_err(|e| format!("GPU signal failed: {e}"))?;
            if self.fence.GetCompletedValue() < self.serial {
                let event = CreateEventW(None, false, false, None)
                    .map_err(|e| format!("Fence event creation failed: {e}"))?;
                let armed = self.fence.SetEventOnCompletion(self.serial, event);
                let result = armed.map(|()| WaitForSingleObject(event, INFINITE));
                CloseHandle(event).map_err(|e| format!("Fence event release failed: {e}"))?;
                if result.map_err(|e| format!("Fence registration failed: {e}"))? != WAIT_OBJECT_0 {
                    return Err("Fence wait failed".into());
                }
            }
            if self.fence.GetCompletedValue() == u64::MAX {
                return Err("D3D12 device removed".into());
            }
        }
        Ok(())
    }
}
