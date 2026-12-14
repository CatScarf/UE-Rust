use super::*;
use std::ops::Range;

pub(super) struct FStructuredClear {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
}

impl FStructuredClear {
    /// Bind the scalar clear value and two aligned uint4 bounds at b0 with the UAV at u0.
    pub(super) fn new(device: &ID3D12Device, code: &[u8]) -> Result<Self, String> {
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
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    Descriptor: D3D12_ROOT_DESCRIPTOR::default(),
                },
                ..Default::default()
            },
        ];
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: parameters.len() as u32,
            pParameters: parameters.as_ptr(),
            ..Default::default()
        };
        let mut signature = None;
        #[allow(unsafe_code)]
        // SAFETY: The parameter slice and output slot remain live through serialization.
        unsafe {
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut signature, None)
        }
        .map_err(|e| format!("Serialize clear signature: {e}"))?;
        let blob = signature.ok_or("Missing clear signature")?;
        #[allow(unsafe_code)]
        // SAFETY: The owned blob retains the signature bytes through synchronous creation.
        let root: ID3D12RootSignature = unsafe {
            let bytes = std::slice::from_raw_parts(
                blob.GetBufferPointer().cast::<u8>(),
                blob.GetBufferSize(),
            );
            device.CreateRootSignature(0, bytes)
        }
        .map_err(|e| format!("Create clear signature: {e}"))?;
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: ManuallyDrop::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: code.as_ptr().cast(),
                BytecodeLength: code.len(),
            },
            ..Default::default()
        };
        #[allow(unsafe_code)]
        // SAFETY: The shader bytecode and root are retained until creation completes.
        let pipeline = unsafe { device.CreateComputePipelineState(&desc) };
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        Ok(Self {
            root,
            pipeline: pipeline.map_err(|e| format!("Create ClearCS pipeline: {e}"))?,
        })
    }

    /// Dispatch bounded writes in chunks below the D3D12 group limit.
    fn dispatch(
        &self,
        list: &ID3D12GraphicsCommandList,
        target: &ID3D12Resource,
        range: Range<u32>,
        value: u32,
    ) {
        let mut start = range.start;
        #[allow(unsafe_code)]
        // SAFETY: The caller validates element bounds and holds the UAV until the queue fence.
        unsafe {
            list.SetPipelineState(&self.pipeline);
            list.SetComputeRootSignature(&self.root);
            list.SetComputeRootUnorderedAccessView(1, target.GetGPUVirtualAddress());
            while start < range.end {
                let count = (range.end - start).min(65535 * 64);
                let constants = [value, 0, 0, 0, start, 0, 0, 0, start + count, 0, 0, 0];
                list.SetComputeRoot32BitConstants(0, 12, constants.as_ptr().cast(), 0);
                list.Dispatch(count.div_ceil(64), 1, 1);
                start += count;
            }
        }
    }
}

impl FD3D12DynamicRHI {
    /// Update a range of a host-visible structured buffer through the mounted compute shader.
    pub fn clear_structured_uint(
        &mut self,
        data: &mut [u32],
        range: Range<u32>,
        value: u32,
    ) -> Result<(), String> {
        if range.start > range.end || range.end as usize > data.len() {
            return Err(format!(
                "Invalid clear range {range:?} for {} elements",
                data.len()
            ));
        }
        if range.is_empty() {
            return Ok(());
        }
        let clear = self
            .structured_clear
            .as_ref()
            .ok_or("Missing mounted ClearCS")?;
        let size = std::mem::size_of_val(data);
        let upload = self
            .buffer(size, D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Clear upload: {e}"))?;
        let readback = self
            .buffer(size, D3D12_HEAP_TYPE_READBACK)
            .map_err(|e| format!("Clear readback: {e}"))?;
        let target = self
            .allocate_buffer(
                size,
                D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            )
            .map_err(|e| format!("Clear target: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: The initialized u32 slice has no padding and remains immutable during upload.
        let bytes = unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), size) };
        Self::upload(&upload, bytes, std::slice::from_ref(&(0..size)))
            .map_err(|e| format!("Stage clear data: {e}"))?;
        #[allow(unsafe_code)]
        // SAFETY: The direct command allocator, pipeline and all equal-sized resources outlive submission.
        let allocator: ID3D12CommandAllocator = unsafe {
            let allocator: ID3D12CommandAllocator = self
                .device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .map_err(|e| format!("Clear allocator: {e}"))?;
            let list: ID3D12GraphicsCommandList = self
                .device
                .CreateCommandList(
                    0,
                    D3D12_COMMAND_LIST_TYPE_DIRECT,
                    &allocator,
                    &clear.pipeline,
                )
                .map_err(|e| format!("Clear commands: {e}"))?;
            list.CopyResource(&target, &upload);
            Self::transition(
                &list,
                &target,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
            clear.dispatch(&list, &target, range, value);
            Self::transition(
                &list,
                &target,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            );
            list.CopyResource(&readback, &target);
            list.Close().map_err(|e| format!("Close clear list: {e}"))?;
            let commands: ID3D12CommandList = list
                .cast()
                .map_err(|e| format!("Clear command interface: {e}"))?;
            self.queue.ExecuteCommandLists(&[Some(commands)]);
            allocator
        };
        self.wait()
            .map_err(|e| format!("Wait for structured clear: {e}"))?;
        drop(allocator);
        let mut ptr = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: The completed readback holds exactly the writable slice's byte length.
        unsafe {
            readback
                .Map(0, None, Some(&mut ptr))
                .map_err(|e| format!("Map cleared data: {e}"))?;
            std::ptr::copy_nonoverlapping(ptr.cast::<u32>(), data.as_mut_ptr(), data.len());
            readback.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        Ok(())
    }
}
