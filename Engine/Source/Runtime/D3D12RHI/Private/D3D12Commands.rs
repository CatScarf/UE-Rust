use super::*;
use render_core::render_graph_allocator::RhiThreadToken;

pub(super) struct FRecording(ID3D12GraphicsCommandList);
pub(super) struct FClosed(ID3D12CommandList);
pub(super) struct FD3D12CommandList<State> {
    state: State,
}

impl FD3D12CommandList<FRecording> {
    /// Take ownership of a newly created graphics list.
    pub(super) fn recording(list: ID3D12GraphicsCommandList) -> Self {
        Self {
            state: FRecording(list),
        }
    }

    /// Borrow the native encoder until closing consumes this recording.
    pub(super) fn encoder(&self) -> &ID3D12GraphicsCommandList {
        &self.state.0
    }

    /// Transfer ownership to the submit path only after a successful native close.
    pub(super) fn close(self) -> Result<FD3D12CommandList<FClosed>, String> {
        let list = self.state.0;
        #[allow(unsafe_code)]
        // SAFETY: Closing consumes the recording state after all encoder borrows have expired.
        unsafe { list.Close() }.map_err(|e| format!("Close direct command list: {e}"))?;
        let commands = list
            .cast()
            .map_err(|e| format!("Query closed command list: {e}"))?;
        Ok(FD3D12CommandList {
            state: FClosed(commands),
        })
    }
}

impl FD3D12CommandList<FClosed> {
    /// Consume the closed list in a single submission on its owning queue.
    pub(super) fn submit(self, _owner: &RhiThreadToken<'_>, queue: &ID3D12CommandQueue) {
        #[allow(unsafe_code)]
        // SAFETY: The closed direct list belongs to this device and the frame retains its allocator.
        unsafe {
            queue.ExecuteCommandLists(&[Some(self.state.0)])
        }
    }
}

impl FD3D12DynamicRHI {
    /// Map graph access to direct-queue states for compute and pixel passes.
    fn compute_state(
        access: render_core::render_graph_definitions::ERHIAccess,
    ) -> Result<D3D12_RESOURCE_STATES, String> {
        use render_core::render_graph_definitions::ERHIAccess as A;
        match access {
            A::UNKNOWN => Ok(D3D12_RESOURCE_STATE_COMMON),
            A::SRV_COMPUTE => Ok(D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
            A::UAV_COMPUTE => Ok(D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
            A::RTV => Ok(D3D12_RESOURCE_STATE_RENDER_TARGET),
            A::COPY_SRC => Ok(D3D12_RESOURCE_STATE_COPY_SOURCE),
            A::INDIRECT_ARGS => Ok(D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT),
            A::COPY_DEST => Ok(D3D12_RESOURCE_STATE_COPY_DEST),
            A::SRV_GRAPHICS => Ok(D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE),
            A::SRV_GRAPHICS_PIXEL => Ok(D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE),
            _ => Err(format!("Unsupported compute access {access:?}")),
        }
    }

    /// Record one validated graph transition for a resource on the direct queue.
    pub(super) fn compute_barrier(
        list: &ID3D12GraphicsCommandList,
        resource: &ID3D12Resource,
        barrier: &render_core::render_graph_pass::FRDGTransition,
    ) -> Result<(), String> {
        let before = Self::compute_state(barrier.before.access)
            .map_err(|e| format!("Producer state: {e}"))?;
        let after = Self::compute_state(barrier.after.access)
            .map_err(|e| format!("Consumer state: {e}"))?;
        if before == after && after == D3D12_RESOURCE_STATE_UNORDERED_ACCESS {
            #[allow(unsafe_code)]
            // SAFETY: A null UAV barrier orders all outstanding unordered writes on this list.
            unsafe {
                list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
                    },
                }]);
            }
        } else {
            FD3D12DynamicRHI::transition(list, resource, before, after);
        }

        Ok(())
    }
    /// Create a dispatch-only signature so indirect execution preserves the deferred root bindings.
    pub(super) fn dispatch_signature(
        device: &ID3D12Device,
    ) -> Result<ID3D12CommandSignature, String> {
        let argument = D3D12_INDIRECT_ARGUMENT_DESC {
            Type: D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH,
            ..Default::default()
        };
        let desc = D3D12_COMMAND_SIGNATURE_DESC {
            ByteStride: std::mem::size_of::<D3D12_DISPATCH_ARGUMENTS>() as u32,
            NumArgumentDescs: 1,
            pArgumentDescs: &argument,
            NodeMask: 0,
        };
        let mut result = None;
        #[allow(unsafe_code)]
        // SAFETY: The single descriptor lives through creation and contains no root argument.
        unsafe { device.CreateCommandSignature(&desc, None, &mut result) }
            .map_err(|e| format!("Create compute dispatch signature: {e}"))?;
        result.ok_or_else(|| "D3D12 returned an empty dispatch signature".into())
    }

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
        Self::copy_format(
            list,
            texture,
            out,
            [size.0, size.1, 1],
            pitch,
            DXGI_FORMAT_B8G8R8A8_UNORM,
        );
    }

    /// Copy a typed texture or volume into a matching placed readback footprint.
    pub(super) fn copy_format(
        list: &ID3D12GraphicsCommandList,
        texture: &ID3D12Resource,
        out: &ID3D12Resource,
        size: [u32; 3],
        pitch: u32,
        format: DXGI_FORMAT,
    ) {
        Self::copy_surface(list, texture, out, size, pitch, format, (0, 0));
    }

    /// Copy a chosen array slice and mip to an aligned region of the destination buffer.
    fn copy_surface(
        list: &ID3D12GraphicsCommandList,
        texture: &ID3D12Resource,
        out: &ID3D12Resource,
        size: [u32; 3],
        pitch: u32,
        format: DXGI_FORMAT,
        location: (u32, u64),
    ) {
        let source = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(texture.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: location.0,
            },
        };
        let dest = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(out.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: location.1,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: format,
                        Width: size[0],
                        Height: size[1],
                        Depth: size[2],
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

    /// Read six faces in D3D order without changing the states of adjacent mip levels.
    pub(super) fn copy_cube_mip(
        list: &ID3D12GraphicsCommandList,
        texture: &ID3D12Resource,
        out: &ID3D12Resource,
        side: u32,
        pitch: u32,
        mip: u32,
        levels: u32,
    ) {
        let stride = u64::from(side) * u64::from(pitch);
        debug_assert!(stride.is_multiple_of(u64::from(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT)));
        for face in 0..6 {
            let index = face * levels + mip;
            Self::transition_subresource(
                list,
                texture,
                index,
                D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            );
            Self::copy_surface(
                list,
                texture,
                out,
                [side, side, 1],
                pitch,
                DXGI_FORMAT_R11G11B10_FLOAT,
                (index, u64::from(face) * stride),
            );
            Self::transition_subresource(
                list,
                texture,
                index,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
                D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
            );
        }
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

    /// Emit a global UAV barrier ordering prior unordered writes on the direct command list.
    pub(super) fn uav_barrier(list: &ID3D12GraphicsCommandList) {
        let barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: Null UAV barriers are unconditionally valid to order prior GPU UAV dispatches.
        unsafe {
            list.ResourceBarrier(&[barrier]);
        }
    }
}
