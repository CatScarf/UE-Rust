use super::*;

struct FFootprint {
    placed: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    end: usize,
}

impl FFootprint {
    /// Return the uncompressed bytes per pixel needed to size staging footprints.
    fn texel_bytes(format: DXGI_FORMAT) -> u32 {
        if format == DXGI_FORMAT_R16G16B16A16_FLOAT {
            8
        } else {
            4
        }
    }

    /// Align subresource starts independently of the row pitch.
    fn new(offset: usize, [width, height]: [u32; 2], format: DXGI_FORMAT) -> Result<Self, String> {
        let start = offset
            .checked_next_multiple_of(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT as usize)
            .ok_or("Texture placement overflow")?;
        let pitch = (width * Self::texel_bytes(format))
            .next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT);
        let end = start
            .checked_add(pitch as usize * height as usize)
            .ok_or("Texture staging overflow")?;
        Ok(Self {
            placed: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: start as u64,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: width,
                    Height: height,
                    Depth: 1,
                    RowPitch: pitch,
                },
            },
            end,
        })
    }

    /// Walk initialized texel bytes only, excluding all alignment padding.
    fn rows(&self) -> impl Iterator<Item = usize> + '_ {
        let shape = &self.placed.Footprint;
        (self.placed.Offset as usize..self.end).step_by(shape.RowPitch as usize)
    }

    /// Pair the placed buffer footprint with a texture subresource for either direction.
    fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        image: &FD3D12Texture,
        mip: u16,
        buffer: &ID3D12Resource,
        position: Option<[u32; 2]>,
    ) {
        let linear = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(buffer.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: self.placed,
            },
        };
        let texture = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(image.resource.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: mip.into(),
            },
        };
        #[allow(unsafe_code)]
        // SAFETY: The region has been checked against both allocations, held until the fence.
        unsafe {
            if let Some([x, y]) = position {
                list.CopyTextureRegion(&texture, x, y, 0, &linear, None);
            } else {
                list.CopyTextureRegion(&linear, 0, 0, 0, &texture, None);
            }
        }
        drop(ManuallyDrop::into_inner(linear.pResource));
        drop(ManuallyDrop::into_inner(texture.pResource));
    }
}

impl FD3D12DynamicRHI {
    /// Submit a complete set of texture operations under one fence.
    pub(super) fn texture_commands(
        &mut self,
        record: impl FnOnce(&ID3D12GraphicsCommandList),
    ) -> Result<(), String> {
        #[allow(unsafe_code)]
        // SAFETY: The allocator and direct command list share this device and outlive execution.
        let (allocator, list) = unsafe {
            let allocator: ID3D12CommandAllocator = self
                .device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .map_err(|e| format!("Texture allocator: {e}"))?;
            let list: ID3D12GraphicsCommandList = self
                .device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                .map_err(|e| format!("Texture command list: {e}"))?;
            (allocator, list)
        };
        record(&list);
        #[allow(unsafe_code)]
        // SAFETY: The recording closure borrows resources retained by its caller through completion.
        unsafe {
            list.Close()
                .map_err(|e| format!("Close texture commands: {e}"))?;
            let commands: ID3D12CommandList = list
                .cast()
                .map_err(|e| format!("Texture command interface: {e}"))?;
            self.queue.ExecuteCommandLists(&[Some(commands)]);
        }
        self.wait()
            .map_err(|e| format!("Wait for texture commands: {e}"))?;
        drop(allocator);
        Ok(())
    }

    /// Batch padded and tightly packed updates into the same mapped upload heap.
    pub fn update_texture_2d(
        &mut self,
        image: &mut FD3D12Texture,
        updates: &[FUpdateTextureRegion2D<'_>],
    ) -> Result<(), String> {
        self.upload_texture_subresources(image, updates, false)
            .map_err(|e| format!("Upload 2D: {e}"))
    }

    /// Copy either independent regions or a complete ordered sequence of array subresources.
    pub(super) fn upload_texture_subresources(
        &mut self,
        image: &mut FD3D12Texture,
        updates: &[FUpdateTextureRegion2D<'_>],
        cube: bool,
    ) -> Result<(), String> {
        image
            .check_owner(&self.device)
            .map_err(|e| format!("Texture update: {e}"))?;
        if cube && updates.len() != usize::from(image.desc.num_mips) * 6 {
            return Err("Incomplete cube upload".into());
        }
        if updates.is_empty() {
            return Ok(());
        }
        let mut size = 0;
        let mut footprints = Vec::with_capacity(updates.len());
        for region in updates {
            region
                .validate(image.desc)
                .map_err(|e| format!("Texture update region: {e}"))?;
            let footprint = FFootprint::new(size, region.size, image.copy_format)
                .map_err(|e| format!("Texture update footprint: {e}"))?;
            size = footprint.end;
            footprints.push(footprint);
        }
        let upload = self
            .buffer(size, D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Texture staging heap: {e}"))?;
        let mut mapped = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: All pitched rows fit the validated input slices and disjoint mapped footprints.
        unsafe {
            upload
                .Map(0, Some(&D3D12_RANGE::default()), Some(&mut mapped))
                .map_err(|e| format!("Map upload texture: {e}"))?;
            for (region, layout) in updates.iter().zip(&footprints) {
                let count = region.size[0] as usize * 4;
                for (row, offset) in layout.rows().enumerate() {
                    let start = row * region.source_pitch;
                    std::ptr::copy_nonoverlapping(
                        region.source[start..].as_ptr(),
                        mapped.cast::<u8>().add(offset),
                        count,
                    );
                }
            }
            upload.Unmap(0, None);
        }
        self.texture_commands(|list| {
            for (index, (region, layout)) in updates.iter().zip(&footprints).enumerate() {
                let subresource = if cube { index as u16 } else { region.mip };
                image.barrier(
                    list,
                    subresource,
                    D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                );
                layout.record(
                    list,
                    image,
                    subresource,
                    &upload,
                    Some(region.dest_position),
                );
                image.barrier(
                    list,
                    subresource,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                );
            }
        })
        .map_err(|e| format!("Upload texture regions: {e}"))
    }

    /// Upload one or more tightly packed RGBA16F array slices without clamping.
    pub(super) fn upload_half_float_slices(
        &mut self,
        image: &mut FD3D12Texture,
        extent: [u32; 2],
        slices: &[&[[u16; 4]]],
    ) -> Result<(), String> {
        image
            .check_owner(&self.device)
            .map_err(|e| format!("Half-float upload: {e}"))?;
        let count = extent[0] as usize * extent[1] as usize;
        if slices.is_empty() || slices.iter().any(|s| s.len() != count) {
            return Err("Invalid half-float slice count or size".into());
        }
        let mut size = 0;
        let mut footprints = Vec::with_capacity(slices.len());
        for _ in slices {
            let footprint = FFootprint::new(size, extent, DXGI_FORMAT_R16G16B16A16_FLOAT)
                .map_err(|e| format!("Half-float footprint: {e}"))?;
            size = footprint.end;
            footprints.push(footprint);
        }
        let upload = self
            .buffer(size, D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Half-float staging heap: {e}"))?;
        let row_bytes = extent[0] as usize * 8;
        let mut mapped = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: Validated slice bounds fill disjoint mapped upload heap footprints.
        unsafe {
            upload
                .Map(0, Some(&D3D12_RANGE::default()), Some(&mut mapped))
                .map_err(|e| format!("Map half-float upload: {e}"))?;
            for (slice, layout) in slices.iter().zip(&footprints) {
                let bytes: &[u8] = bytemuck::cast_slice(slice);
                for (row, offset) in layout.rows().enumerate() {
                    let start = row * row_bytes;
                    std::ptr::copy_nonoverlapping(
                        bytes[start..].as_ptr(),
                        mapped.cast::<u8>().add(offset),
                        row_bytes,
                    );
                }
            }
            upload.Unmap(0, None);
        }
        self.texture_commands(|list| {
            for (index, layout) in footprints.iter().enumerate() {
                let subresource = index as u16;
                image.barrier(
                    list,
                    subresource,
                    D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                );
                layout.record(list, image, subresource, &upload, Some([0, 0]));
                image.barrier(
                    list,
                    subresource,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                );
            }
        })
        .map_err(|e| format!("Upload half-float slices: {e}"))
    }

    /// Build pitched RGBA16F footprints across six face-major cube mip chains.
    fn cube_half_float_footprints(
        size: u32,
        num_mips: u16,
        mips: &[Vec<u8>],
    ) -> Result<(usize, Vec<FFootprint>), String> {
        let expected = usize::from(num_mips) * 6;
        if num_mips == 0 || mips.len() != expected {
            return Err("Invalid half-float cube mip count".into());
        }
        let mut total = 0usize;
        let mut footprints = Vec::with_capacity(expected);
        for face in 0..6usize {
            for mip in 0..usize::from(num_mips) {
                let side = (size >> mip).max(1);
                let idx = face * usize::from(num_mips) + mip;
                let expected_bytes = side as usize * side as usize * 8;
                if mips[idx].len() != expected_bytes {
                    return Err(format!("Cube face {face} mip {mip} byte mismatch"));
                }
                let footprint =
                    FFootprint::new(total, [side, side], DXGI_FORMAT_R16G16B16A16_FLOAT)
                        .map_err(|e| format!("Half-float cube footprint: {e}"))?;
                total = footprint.end;
                footprints.push(footprint);
            }
        }
        Ok((total, footprints))
    }

    /// Upload six face-major RGBA16F cubemap mip chains without normalization.
    pub(super) fn upload_half_float_cube(
        &mut self,
        image: &mut FD3D12Texture,
        size: u32,
        mips: &[Vec<u8>],
    ) -> Result<(), String> {
        image
            .check_owner(&self.device)
            .map_err(|e| format!("Half-float cube upload: {e}"))?;
        let num_mips = image.desc.num_mips;
        let (total, footprints) = Self::cube_half_float_footprints(size, num_mips, mips)?;
        let upload = self
            .buffer(total, D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Half-float cube staging: {e}"))?;
        let mut mapped = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: Validated face/mip footprints fit disjoint spans of the staging buffer.
        unsafe {
            upload
                .Map(0, Some(&D3D12_RANGE::default()), Some(&mut mapped))
                .map_err(|e| format!("Map half-float cube upload: {e}"))?;
            for (src, layout) in mips.iter().zip(&footprints) {
                let row_bytes = layout.placed.Footprint.Width as usize * 8;
                for (row, offset) in layout.rows().enumerate() {
                    let start = row * row_bytes;
                    std::ptr::copy_nonoverlapping(
                        src[start..].as_ptr(),
                        mapped.cast::<u8>().add(offset),
                        row_bytes,
                    );
                }
            }
            upload.Unmap(0, None);
        }
        self.texture_commands(|list| {
            for (index, layout) in footprints.iter().enumerate() {
                let subresource = index as u16;
                image.barrier(
                    list,
                    subresource,
                    D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                );
                layout.record(list, image, subresource, &upload, Some([0, 0]));
                image.barrier(
                    list,
                    subresource,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                );
            }
        })
        .map_err(|e| format!("Upload half-float cube: {e}"))
    }

    /// Return tightly packed RGBA texels after the selected mip reaches the readback heap.
    pub fn read_texture_2d(&mut self, image: &FD3D12Texture, mip: u16) -> Result<Vec<u8>, String> {
        image
            .check_owner(&self.device)
            .map_err(|e| format!("Texture read: {e}"))?;
        let extent = image
            .desc
            .mip_extent(mip)
            .map_err(|e| format!("Read texture mip: {e}"))?;
        let layout = FFootprint::new(0, extent, image.copy_format)
            .map_err(|e| format!("Read texture layout: {e}"))?;
        let readback = self
            .buffer(layout.end, D3D12_HEAP_TYPE_READBACK)
            .map_err(|e| format!("Texture readback heap: {e}"))?;
        self.texture_commands(|list| {
            image.barrier(
                list,
                mip,
                D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            );
            layout.record(list, image, mip, &readback, None);
            image.barrier(
                list,
                mip,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
                D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
            );
        })
        .map_err(|e| format!("Read back texture: {e}"))?;
        let row = extent[0] as usize * 4;
        let mut result = vec![0; row * extent[1] as usize];
        let mut mapped = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: The fenced GPU copy initializes exactly the texel span read from each row.
        unsafe {
            readback
                .Map(0, None, Some(&mut mapped))
                .map_err(|e| format!("Map texture readback: {e}"))?;
            for (dst, offset) in result.chunks_exact_mut(row).zip(layout.rows()) {
                std::ptr::copy_nonoverlapping(
                    mapped.cast::<u8>().add(offset),
                    dst.as_mut_ptr(),
                    row,
                );
            }
            readback.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        Ok(result)
    }
}
