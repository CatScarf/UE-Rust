use super::*;

impl FDynamicRHI for FD3D12DynamicRHI {
    /// Draw the global scene pass into the actual DXGI backbuffer.
    fn draw(&mut self, frame: FRHIFrame<'_>) -> Result<Option<Vec<u8>>, String> {
        let (w, h) = (frame.width, frame.height);
        if w == 0
            || h == 0
            || w > 16384
            || h > 16384
            || frame.slate.len() != w as usize * h as usize * 4
            || frame.scene.len() < 80
        {
            return Err("Invalid native frame dimensions or inputs".into());
        }
        if (w, h) != self.size {
            #[allow(unsafe_code)]
            // SAFETY: Previous frame submission is fenced and all references to its backbuffer have expired.
            unsafe {
                self.chain.ResizeBuffers(
                    2,
                    w,
                    h,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )
            }
            .map_err(|e| format!("DXGI resize failed: {e}"))?;
            self.size = (w, h);
        }
        if self
            .uploads
            .as_ref()
            .is_none_or(|(_, _, a, b)| *a < frame.scene.len() || *b < frame.slate.len())
        {
            self.uploads = Some((
                self.buffer(frame.scene.len(), false)
                    .map_err(|e| format!("Scene buffer failed: {e}"))?,
                self.buffer(frame.slate.len(), false)
                    .map_err(|e| format!("Slate buffer failed: {e}"))?,
                frame.scene.len(),
                frame.slate.len(),
            ));
        }
        let (scene, slate, _, _) = self.uploads.as_ref().ok_or("Missing upload buffers")?;
        Self::upload(scene, frame.scene).map_err(|e| format!("Scene upload failed: {e}"))?;
        Self::upload(slate, frame.slate).map_err(|e| format!("Slate upload failed: {e}"))?;
        self.present(frame.vertices.constants(), None, frame.capture)
            .map_err(|e| format!("Scene submission failed: {e}"))
    }
}

impl FD3D12DynamicRHI {
    /// Run the external floating-point visibility clear on the current swap chain.
    pub fn clear_visibility(
        &mut self,
        value: f32,
        capture: bool,
    ) -> Result<Option<Vec<u8>>, String> {
        if !value.is_finite() {
            return Err("Non-finite visibility value".into());
        }
        let geometry = render_core::vertex::FVertexFactory::fullscreen();
        self.present(geometry.constants(), Some(value), capture)
            .map_err(|e| format!("Visibility clear failed: {e}"))
    }

    /// Submit a fullscreen pass and optionally return a tightly packed BGRA readback.
    fn present(
        &mut self,
        vertices: [u32; 6],
        clear: Option<f32>,
        capture: bool,
    ) -> Result<Option<Vec<u8>>, String> {
        let (w, h) = self.size;
        let pipeline = if clear.is_some() {
            self.visibility_clear
                .as_ref()
                .ok_or("No external visibility shader configured")?
        } else {
            &self.pipeline
        };
        let pitch = (w * 4).next_multiple_of(256);
        let readback = if capture {
            Some(
                self.buffer((pitch * h) as usize, true)
                    .map_err(|e| format!("Readback allocation failed: {e}"))?,
            )
        } else {
            None
        };
        #[allow(unsafe_code)]
        // SAFETY: The heap, command allocator and backbuffer are retained through the fence below.
        let (target, allocator, list) = unsafe {
            let target: ID3D12Resource = self
                .chain
                .GetBuffer(self.chain.GetCurrentBackBufferIndex())
                .map_err(|e| format!("Backbuffer unavailable: {e}"))?;
            let allocator: ID3D12CommandAllocator = self
                .device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .map_err(|e| format!("Command allocator failed: {e}"))?;
            let list: ID3D12GraphicsCommandList = self
                .device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, pipeline)
                .map_err(|e| format!("Command list failed: {e}"))?;
            (target, allocator, list)
        };
        Self::transition(
            &list,
            &target,
            D3D12_RESOURCE_STATE_PRESENT,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        let values = [0, clear.unwrap_or_default().to_bits()];
        #[allow(unsafe_code)]
        // SAFETY: Both constant arrays are live and the scene PSO uses the two retained upload buffers.
        unsafe {
            let rtv = self.rtv.GetCPUDescriptorHandleForHeapStart();
            self.device.CreateRenderTargetView(&target, None, rtv);
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                Width: w as f32,
                Height: h as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]);
            list.RSSetScissorRects(&[RECT {
                right: w as i32,
                bottom: h as i32,
                ..Default::default()
            }]);
            list.SetGraphicsRootSignature(&self.root);
            if clear.is_none() {
                let (scene, slate, _, _) = self
                    .uploads
                    .as_ref()
                    .ok_or("Missing scene upload buffers")?;
                list.SetGraphicsRootShaderResourceView(0, scene.GetGPUVirtualAddress());
                list.SetGraphicsRootShaderResourceView(1, slate.GetGPUVirtualAddress());
            }
            list.SetGraphicsRoot32BitConstants(3, 2, values.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(2, 6, vertices.as_ptr().cast(), 0);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.DrawInstanced(3, 1, 0, 0);
        }
        let mut state = D3D12_RESOURCE_STATE_RENDER_TARGET;
        if let Some(buffer) = &readback {
            Self::transition(&list, &target, state, D3D12_RESOURCE_STATE_COPY_SOURCE);
            state = D3D12_RESOURCE_STATE_COPY_SOURCE;
            Self::copy(&list, &target, buffer, self.size, pitch);
        }
        Self::transition(&list, &target, state, D3D12_RESOURCE_STATE_PRESENT);
        let commands: ID3D12CommandList = list
            .cast()
            .map_err(|e| format!("Command interface unavailable: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: Only a successfully closed list is submitted to its matching direct queue.
        let presented = unsafe {
            list.Close()
                .map_err(|e| format!("Command recording failed: {e}"))?;
            self.queue.ExecuteCommandLists(&[Some(commands)]);
            self.chain.Present(1, DXGI_PRESENT(0))
        };
        self.wait()
            .map_err(|e| format!("Frame synchronization failed: {e}"))?;
        drop(allocator);
        presented
            .ok()
            .map_err(|e| format!("DXGI presentation failed: {e}"))?;
        let Some(buffer) = readback else {
            return Ok(None);
        };
        let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
        let mut ptr = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: The fence completed, mapped length equals the allocation, and all rows are copied before unmapping.
        unsafe {
            buffer
                .Map(0, None, Some(&mut ptr))
                .map_err(|e| format!("Readback mapping failed: {e}"))?;
            let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), (pitch * h) as usize);
            for row in bytes.chunks_exact(pitch as usize) {
                pixels.extend_from_slice(&row[..w as usize * 4]);
            }
            buffer.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        Ok(Some(pixels))
    }
}
