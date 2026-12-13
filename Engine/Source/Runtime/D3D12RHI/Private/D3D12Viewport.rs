use super::*;

impl FDynamicRHI for FD3D12DynamicRHI {
    /// Request timestamp collection without allocating a backbuffer readback.
    fn set_gpu_timing(&mut self, enabled: bool) {
        self.profile_gpu = enabled;
    }

    /// Expose completed GPU intervals independently of the host presentation duration.
    fn gpu_timings(&self) -> Option<rhi::FGPUTimings> {
        self.timings
    }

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
        for view in frame.additional_views {
            let [l, t, r, b] = view.scissor;
            if l < 0
                || t < 0
                || r <= l
                || b <= t
                || r > w as i32
                || b > h as i32
                || !view.scene_offset.is_multiple_of(16)
                || view.scene_offset > frame.scene.len() - 80
            {
                return Err(format!(
                    "Invalid secondary view {:?} at {}",
                    view.scissor, view.scene_offset
                ));
            }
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
        // Keep the previous target valid only while every compute input is unchanged.
        let previous = self.previous.take();
        let reuse = previous.as_ref().is_some_and(|state| {
            Some(state.rect) == frame.primary_view
                && state.probes == frame.screen_probes
                && state.scene == frame.scene
        });
        if !reuse {
            self.stage_buffer(0, frame.scene)
                .map_err(|e| format!("Stage scene: {e}"))?;
        }
        self.stage_buffer(1, frame.slate)
            .map_err(|e| format!("Stage Slate: {e}"))?;
        if let Some([left, top, width, height, x, y]) = frame.primary_view {
            if width == 0
                || height == 0
                || left > w
                || top > h
                || width > w - left
                || height > h - top
                || x == 0
                || y == 0
                || x > 16384
                || y > 16384
            {
                return Err(format!(
                    "Invalid primary view {:?} for {w}x{h}",
                    frame.primary_view
                ));
            }
            if frame.screen_probes {
                let size = x.div_ceil(16) as usize * y.div_ceil(16) as usize * (6 + 2 * 64) * 8;
                if self
                    .probes
                    .as_ref()
                    .is_none_or(|(_, capacity)| *capacity < size)
                {
                    let allocate = || {
                        self.allocate_buffer(
                            size,
                            D3D12_HEAP_TYPE_DEFAULT,
                            D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                        )
                        .map_err(|e| format!("Allocate screen probes for {x}x{y}: {e}"))
                    };
                    let input = allocate().map_err(|e| format!("Create probe capture: {e}"))?;
                    let output = allocate().map_err(|e| format!("Create filter scratch: {e}"))?;
                    self.probes = Some(([input, output], size));
                }
            }
            let bytes = x as usize * y as usize * 8;
            if self
                .primary
                .as_ref()
                .is_none_or(|(_, capacity)| *capacity < bytes)
            {
                let buffer = self
                    .allocate_buffer(
                        bytes,
                        D3D12_HEAP_TYPE_DEFAULT,
                        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    )
                    .map_err(|e| format!("Allocate {x}x{y} primary scene: {e}"))?;
                self.primary = Some((buffer, bytes));
            }
        }
        let result = self
            .present(
                frame.vertices.constants(),
                None,
                frame.capture,
                frame.primary_view.map(|rect| (rect, reuse)),
                frame.screen_probes,
                frame.additional_views,
            )
            .map_err(|e| format!("Scene submission failed: {e}"))?;
        if let Some(rect) = frame.primary_view {
            let mut scene = previous.map(|state| state.scene).unwrap_or_default();
            if !reuse {
                scene.clear();
                scene.extend_from_slice(frame.scene);
            }
            self.previous = Some(FPrimaryViewState {
                rect,
                probes: frame.screen_probes,
                scene,
            });
        }
        Ok(result)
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
        self.present(geometry.constants(), Some(value), capture, None, false, &[])
            .map_err(|e| format!("Visibility clear failed: {e}"))
    }

    /// Submit a fullscreen pass and optionally return a tightly packed BGRA readback.
    fn present(
        &mut self,
        vertices: [u32; 6],
        clear: Option<f32>,
        capture: bool,
        primary: Option<([u32; 6], bool)>,
        screen_probes: bool,
        additional_views: &[rhi::FRHIView],
    ) -> Result<Option<Vec<u8>>, String> {
        self.timings = None;
        let mut queries = if capture || self.profile_gpu {
            Some(match self.query_heap.take() {
                Some(mut heap) => {
                    heap.reset();
                    heap
                }
                None => query::FD3D12QueryHeap::new(self)
                    .map_err(|e| format!("Prepare frame profiling: {e}"))?,
            })
        } else {
            None
        };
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
                self.buffer((pitch * h) as usize, D3D12_HEAP_TYPE_READBACK)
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
        let mut stamp = || {
            if let Some(q) = &mut queries {
                q.stamp(&list);
            }
        };
        stamp();
        let (primary, reuse) = primary.unzip();
        let reuse = reuse.unwrap_or_default();
        if clear.is_none() {
            for (i, buffer) in self.uploads.iter().enumerate().skip(usize::from(reuse)) {
                buffer
                    .as_ref()
                    .ok_or_else(|| format!("Missing shader buffer {i}"))?
                    .copy_to_device(&list);
            }
        }
        stamp();
        let mut dimensions = [0u32; 8];
        dimensions[..6].copy_from_slice(&primary.unwrap_or_default());
        let mut source = 0;
        if let Some([_, _, _, _, x, y]) = primary {
            let (buffer, _) = self.primary.as_ref().ok_or("Missing primary buffer")?;
            #[allow(unsafe_code)]
            // SAFETY: The retained primary buffer remains allocated through presentation.
            unsafe {
                source = buffer.GetGPUVirtualAddress();
            }
            if reuse {
                Self::transition(
                    &list,
                    buffer,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                );
            } else {
                let scene = self.uploads[0].as_ref().ok_or("Missing compute scene")?;
                Self::transition(
                    &list,
                    buffer,
                    D3D12_RESOURCE_STATE_COMMON,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                );
                #[allow(unsafe_code)]
                // SAFETY: Validated scene and primary resources remain live through both dispatches.
                unsafe {
                    list.SetPipelineState(&self.primary_pipeline);
                    list.SetComputeRootSignature(&self.root);
                    list.SetComputeRootShaderResourceView(0, scene.device.GetGPUVirtualAddress());
                    if screen_probes {
                        let (pair, _) = self.probes.as_ref().ok_or("No allocated probe atlas")?;
                        let atlas = &pair[0];
                        Self::transition(
                            &list,
                            atlas,
                            D3D12_RESOURCE_STATE_COMMON,
                            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                        );
                        list.SetPipelineState(&self.probe_pipeline);
                        dimensions[6] = 16;
                        list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
                        list.SetComputeRootUnorderedAccessView(5, atlas.GetGPUVirtualAddress());
                        list.Dispatch(x.div_ceil(16), y.div_ceil(16), 1);
                        Self::transition(
                            &list,
                            atlas,
                            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                        );
                        stamp();
                        list.SetPipelineState(&self.filter_pipeline);
                        for pass in 0..3 {
                            let read = &pair[pass % 2];
                            let write = &pair[1 - pass % 2];
                            let before = if pass == 0 {
                                D3D12_RESOURCE_STATE_COMMON
                            } else {
                                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE
                            };
                            Self::transition(
                                &list,
                                write,
                                before,
                                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                            );
                            dimensions[7] = u32::from(pass == 2);
                            list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
                            list.SetComputeRootShaderResourceView(6, read.GetGPUVirtualAddress());
                            list.SetComputeRootUnorderedAccessView(5, write.GetGPUVirtualAddress());
                            list.Dispatch(x.div_ceil(16), y.div_ceil(16), 1);
                            Self::transition(
                                &list,
                                write,
                                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                            );
                        }
                        dimensions[7] = 0;
                        list.SetComputeRootShaderResourceView(6, pair[1].GetGPUVirtualAddress());
                        list.SetPipelineState(&self.primary_pipeline);
                    } else {
                        stamp();
                        list.SetComputeRootShaderResourceView(
                            6,
                            scene.device.GetGPUVirtualAddress(),
                        );
                    }
                    list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
                    stamp();
                    list.SetComputeRootUnorderedAccessView(5, source);
                    list.Dispatch(x.div_ceil(8), y.div_ceil(8), 1);
                    list.SetPipelineState(pipeline);
                }
                Self::transition(
                    &list,
                    buffer,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                );
            }
        }
        if primary.is_none() || reuse {
            stamp();
            stamp();
        }
        stamp();
        let values = [0, clear.unwrap_or_default().to_bits()];
        #[allow(unsafe_code)]
        // SAFETY: Both constant arrays are live and the scene PSO uses the two fenced device buffers.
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
                for (i, buffer) in self.uploads.iter().enumerate() {
                    let resource = buffer
                        .as_ref()
                        .ok_or_else(|| format!("Missing device buffer {i}"))?;
                    list.SetGraphicsRootShaderResourceView(
                        i as u32,
                        resource.device.GetGPUVirtualAddress(),
                    );
                }
            }
            dimensions[6] = 0;
            list.SetGraphicsRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
            list.SetGraphicsRootShaderResourceView(6, source);
            list.SetGraphicsRoot32BitConstants(3, 2, values.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(2, 6, vertices.as_ptr().cast(), 0);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.DrawInstanced(3, 1, 0, 0);
            if !additional_views.is_empty() {
                let base = self.uploads[0]
                    .as_ref()
                    .ok_or("Missing scene upload for view family")?
                    .device
                    .GetGPUVirtualAddress();
                dimensions.fill(0);
                list.SetGraphicsRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
                for view in additional_views {
                    let [left, top, right, bottom] = view.scissor;
                    list.RSSetScissorRects(&[RECT {
                        left,
                        top,
                        right,
                        bottom,
                    }]);
                    list.SetGraphicsRootShaderResourceView(0, base + view.scene_offset as u64);
                    list.DrawInstanced(3, 1, 0, 0);
                }
            }
        }
        stamp();
        let mut state = D3D12_RESOURCE_STATE_RENDER_TARGET;
        if let Some(buffer) = &readback {
            Self::transition(&list, &target, state, D3D12_RESOURCE_STATE_COPY_SOURCE);
            state = D3D12_RESOURCE_STATE_COPY_SOURCE;
            Self::copy(&list, &target, buffer, self.size, pitch);
        }
        Self::transition(&list, &target, state, D3D12_RESOURCE_STATE_PRESENT);
        stamp();
        if let Some(q) = &queries {
            q.resolve(&list);
        }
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
        if let Some(q) = &queries {
            let mut times = q
                .timings()
                .map_err(|e| format!("Collect frame timings: {e}"))?;
            if primary.is_none() || reuse {
                times.primary = std::time::Duration::ZERO;
            }
            if primary.is_none() || reuse || !screen_probes {
                times.gather = std::time::Duration::ZERO;
                times.filter = std::time::Duration::ZERO;
            }
            if !capture {
                times.readback = std::time::Duration::ZERO;
            }
            self.timings = Some(times);
            self.query_heap = queries;
        }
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
