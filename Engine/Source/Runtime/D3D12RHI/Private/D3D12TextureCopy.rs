use super::*;

pub(super) struct FBlockCopyRegion {
    source: D3D12_BOX,
    destination: [u32; 2],
}

impl FBlockCopyRegion {
    /// Validate a capture rectangle and convert only its source to four-by-four block units.
    pub(super) fn new(
        rect: [[u32; 2]; 2],
        destination: [u32; 2],
        capture_size: [u32; 2],
        physical_size: [u32; 2],
    ) -> Result<Self, String> {
        let [min, max] = rect;
        for axis in 0..2 {
            let start = destination[axis];
            if !min[axis].is_multiple_of(4)
                || !max[axis].is_multiple_of(4)
                || !start.is_multiple_of(4)
                || min[axis] >= max[axis]
                || max[axis] > capture_size[axis]
                || start
                    .checked_add(max[axis] - min[axis])
                    .is_none_or(|end| end > physical_size[axis])
            {
                return Err(format!(
                    "Invalid block transfer {rect:?} to {destination:?}"
                ));
            }
        }
        Ok(Self {
            source: D3D12_BOX {
                left: min[0] / 4,
                top: min[1] / 4,
                front: 0,
                right: max[0] / 4,
                bottom: max[1] / 4,
                back: 1,
            },
            destination,
        })
    }

    /// Cover the persistent atlas with the temporary clear texture in row-major order.
    pub(super) fn clear_regions(
        capture: [u32; 2],
        physical: [u32; 2],
    ) -> Result<Vec<Self>, String> {
        if capture.contains(&0) {
            return Err("Empty surface clear tile".into());
        }
        let mut regions = Vec::new();
        for y in (0..physical[1]).step_by(capture[1] as usize) {
            for x in (0..physical[0]).step_by(capture[0] as usize) {
                let end = [
                    capture[0].min(physical[0] - x),
                    capture[1].min(physical[1] - y),
                ];
                regions.push(
                    Self::new([[0, 0], end], [x, y], capture, physical)
                        .map_err(|e| format!("Tile compressed clear: {e}"))?,
                );
            }
        }
        Ok(regions)
    }
}

#[derive(Clone)]
pub(super) struct FTextureCopy {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
}

impl FTextureCopy {
    /// Bind the three packed uint3 fields and a contiguous t0/u0 descriptor pair.
    pub(super) fn new(device: &ID3D12Device, code: &[u8]) -> Result<Self, String> {
        let ranges = [
            D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            D3D12_DESCRIPTOR_RANGE_TYPE_UAV,
        ]
        .map(|kind| D3D12_DESCRIPTOR_RANGE {
            RangeType: kind,
            NumDescriptors: 1,
            OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND,
            ..Default::default()
        });
        let parameters = [
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Constants: D3D12_ROOT_CONSTANTS {
                        Num32BitValues: 12,
                        ..Default::default()
                    },
                },
                ..Default::default()
            },
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                        NumDescriptorRanges: ranges.len() as u32,
                        pDescriptorRanges: ranges.as_ptr(),
                    },
                },
                ..Default::default()
            },
        ];
        let root = uav::compute_root(device, &parameters)
            .map_err(|e| format!("Texture copy root: {e}"))?;
        let pipeline = uav::compute_pso(device, &root, code)
            .map_err(|e| format!("CopyTextureCS pipeline: {e}"))?;
        Ok(Self { root, pipeline })
    }

    /// Expand a sampled texture through the mounted floating-point DumpTexture permutation.
    pub(super) fn stage_texture(
        &self,
        device: &ID3D12Device,
        list: &ID3D12GraphicsCommandList,
        source: &ID3D12Resource,
        output: &ID3D12Resource,
        extent: [u32; 2],
    ) -> Result<ID3D12DescriptorHeap, String> {
        if extent.iter().any(|n| !n.is_multiple_of(8)) {
            return Err(format!("Invalid texture dump dispatch {extent:?}"));
        }
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 2,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: The two typed textures and the returned descriptor heap survive queue execution.
        unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Allocate dump texture views: {e}"))?;
            let mut slot = heap.GetCPUDescriptorHandleForHeapStart();
            device.CreateShaderResourceView(source, None, slot);
            slot.ptr += device.GetDescriptorHandleIncrementSize(desc.Type) as usize;
            device.CreateUnorderedAccessView(output, None, None, slot);
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetComputeRootSignature(&self.root);
            list.SetPipelineState(&self.pipeline);
            list.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
            list.Dispatch(extent[0] / 8, extent[1] / 8, 1);
            Ok(heap)
        }
    }

    /// Build one immutable view pair per dispatch to prevent descriptor reuse before execution.
    fn views(
        device: &ID3D12Device,
        src: &FD3D12Texture,
        dst: &FD3D12Texture,
        regions: &[FRHICopyTextureInfo],
    ) -> Result<(ID3D12DescriptorHeap, usize), String> {
        let count =
            u32::try_from(regions.len()).map_err(|e| format!("Texture region count: {e}"))?;
        let kind = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: kind,
            NumDescriptors: count
                .checked_mul(2)
                .ok_or("Texture descriptor count overflow")?,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: The validated region count reserves exactly two descriptors per mip pair.
        let (heap, stride, mut cpu) = unsafe {
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Texture descriptor heap: {e}"))?;
            let stride = device.GetDescriptorHandleIncrementSize(kind) as usize;
            let cpu = heap.GetCPUDescriptorHandleForHeapStart();
            (heap, stride, cpu)
        };
        for region in regions {
            let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV {
                        MostDetailedMip: region.source_mip.into(),
                        MipLevels: 1,
                        ..Default::default()
                    },
                },
            };
            let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_UAV {
                        MipSlice: region.dest_mip.into(),
                        PlaneSlice: 0,
                    },
                },
            };
            #[allow(unsafe_code)]
            // SAFETY: Both resources use the selected format and their mip indices were checked.
            unsafe {
                device.CreateShaderResourceView(&src.resource, Some(&srv), cpu);
                cpu.ptr += stride;
                device.CreateUnorderedAccessView(&dst.resource, None, Some(&uav), cpu);
                cpu.ptr += stride;
            }
        }
        Ok((heap, stride * 2))
    }

    /// Match the native constant-buffer packing and dispatch one workgroup per 8x8 tile.
    fn dispatch(
        list: &ID3D12GraphicsCommandList,
        table: D3D12_GPU_DESCRIPTOR_HANDLE,
        region: &FRHICopyTextureInfo,
    ) {
        let [dx, dy] = region.dest_position;
        let [sx, sy] = region.source_position;
        let [w, h] = region.size;
        let constants = [dx, dy, 0, 0, sx, sy, 0, 0, w, h, 1, 0];
        #[allow(unsafe_code)]
        // SAFETY: The bound signature accepts twelve DWORDs and the live heap owns both views.
        unsafe {
            list.SetComputeRootDescriptorTable(1, table);
            list.SetComputeRoot32BitConstants(0, 12, constants.as_ptr().cast(), 0);
            list.Dispatch(w.div_ceil(8), h.div_ceil(8), 1);
        }
    }
}

impl FD3D12DynamicRHI {
    /// Copy uint4 source blocks into BC texel coordinates without a host-side conversion.
    pub(super) fn copy_texture_blocks(
        list: &ID3D12GraphicsCommandList,
        source: &ID3D12Resource,
        destination: &ID3D12Resource,
        regions: &[FBlockCopyRegion],
    ) {
        let location = |resource: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(resource.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        let src = location(source);
        let dst = location(destination);
        for region in regions {
            let [x, y] = region.destination;
            #[allow(unsafe_code)]
            // SAFETY: Block-aligned copies were bounded against both textures during region creation.
            unsafe {
                list.CopyTextureRegion(&dst, x, y, 0, &src, Some(&region.source));
            }
        }
        drop(ManuallyDrop::into_inner(src.pResource));
        drop(ManuallyDrop::into_inner(dst.pResource));
    }

    /// Copy GPU-resident regions in order with the mounted UE texture compute permutation.
    pub fn copy_texture_2d(
        &mut self,
        src: &FD3D12Texture,
        dst: &mut FD3D12Texture,
        regions: &[FRHICopyTextureInfo],
    ) -> Result<(), String> {
        if regions.is_empty() {
            return Ok(());
        }
        src.check_owner(&self.device)
            .map_err(|e| format!("Texture copy source: {e}"))?;
        dst.check_owner(&self.device)
            .map_err(|e| format!("Texture copy target: {e}"))?;
        for region in regions {
            region
                .validate(src.desc, dst.desc)
                .map_err(|e| format!("Texture copy region: {e}"))?;
        }
        let copy = self
            .texture_copy
            .clone()
            .ok_or("CopyTextureCS requires a mounted engine shader directory")?;
        let (heap, step) = FTextureCopy::views(&self.device, src, dst, regions)
            .map_err(|e| format!("Copy views: {e}"))?;
        self.texture_commands(|list| {
            #[allow(unsafe_code)]
            // SAFETY: The signature, shader and descriptor heap remain live through the queue fence.
            let mut table = unsafe {
                list.SetPipelineState(&copy.pipeline);
                list.SetComputeRootSignature(&copy.root);
                list.SetDescriptorHeaps(&[Some(heap.clone())]);
                heap.GetGPUDescriptorHandleForHeapStart()
            };
            for region in regions {
                dst.barrier(
                    list,
                    region.dest_mip,
                    D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                );
                FTextureCopy::dispatch(list, table, region);
                dst.barrier(
                    list,
                    region.dest_mip,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE,
                );
                table.ptr += step as u64;
            }
        })
        .map_err(|e| format!("CopyTextureCS submission: {e}"))
    }
}
