use super::*;
use rhi::FRHIReflectionParameters;

pub(super) struct FReflectionPass {
    pipeline: ID3D12PipelineState,
    linear: Option<(ID3D12Resource, usize)>,
    parameters: Option<FRHIReflectionParameters>,
    size: [u32; 2],
    bytes: usize,
}

impl FReflectionPass {
    /// Share the root layout and scene textures of the deferred lighting dispatch.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        code: &[u8],
    ) -> Result<Self, String> {
        let pipeline = uav::compute_pso(device, root, code)
            .map_err(|e| format!("Create reflection resolve: {e}"))?;
        Ok(Self {
            pipeline,
            linear: None,
            parameters: None,
            size: [0; 2],
            bytes: 0,
        })
    }

    /// Reserve two packed half-float colors per primary pixel, before exposure and tonemapping.
    pub(super) fn configure(
        &mut self,
        parameters: Option<FRHIReflectionParameters>,
        size: [u32; 2],
    ) -> Result<(), String> {
        self.parameters = parameters;
        self.size = size;
        self.bytes = 0;
        if let Some(p) = parameters {
            if !(0.0..=1.).contains(&p.max_roughness)
                || !(0.0..=1.).contains(&p.intensity)
                || !(0.0..=1.).contains(&p.fade_length)
                || p.iterations > 100
                || !p.world_trace_distance.is_finite()
                || p.world_trace_distance < 0.
                || (p.iterations == 0 && p.world_trace_distance == 0.)
            {
                return Err(format!("Invalid reflection settings {p:?}"));
            }
            self.bytes = (size[0] as usize)
                .checked_mul(size[1] as usize)
                .and_then(|pixels| pixels.checked_mul(16))
                .ok_or("Reflection extent overflow")?;
        }
        Ok(())
    }

    /// Avoid creating a second resolve pass for views without dedicated reflection rays.
    pub(super) fn active(&self) -> bool {
        self.parameters.is_some()
    }

    /// Reuse the high-water allocation when the view shrinks.
    pub(super) fn missing_storage(&self) -> Option<usize> {
        let capacity = self.linear.as_ref().map_or(0, |(_, bytes)| *bytes);
        (self.bytes > capacity).then_some(self.bytes)
    }

    /// Install the new UAV after completing the previous frame.
    pub(super) fn install(&mut self, buffer: ID3D12Resource, bytes: usize) {
        self.linear = Some((buffer, bytes));
    }

    /// Send linear lighting to scratch storage only when reflections will consume it.
    pub(super) fn begin(
        &self,
        list: &ID3D12GraphicsCommandList,
        output: u64,
    ) -> Result<(), String> {
        let mut constants = [0u32; 5];
        let target = if let Some(p) = self.parameters {
            constants = [
                p.max_roughness.to_bits(),
                p.fade_length.to_bits(),
                p.intensity.to_bits(),
                p.iterations | (u32::from(p.downsample) << 8),
                p.world_trace_distance.to_bits(),
            ];
            let (radiance, _) = self
                .linear
                .as_ref()
                .ok_or("Missing reflection input buffer")?;
            FD3D12DynamicRHI::transition(
                list,
                radiance,
                D3D12_RESOURCE_STATE_COMMON,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            );
            #[allow(unsafe_code)]
            // SAFETY: This buffer is retained until the frame fence and sized for both lighting planes.
            unsafe {
                radiance.GetGPUVirtualAddress()
            }
        } else {
            output
        };
        #[allow(unsafe_code)]
        // SAFETY: The root signature contains a five-word parameter block and the output UAV.
        unsafe {
            list.SetComputeRoot32BitConstants(9, 5, constants.as_ptr().cast(), 0);
            list.SetComputeRootUnorderedAccessView(5, target);
        }
        Ok(())
    }

    /// Transition lighting to read-only before tracing and writing the final display color.
    pub(super) fn resolve(
        &self,
        list: &ID3D12GraphicsCommandList,
        output: u64,
    ) -> Result<(), String> {
        let (radiance, _) = self
            .linear
            .as_ref()
            .ok_or("Missing linear reflection input")?;
        FD3D12DynamicRHI::transition(
            list,
            radiance,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        );
        #[allow(unsafe_code)]
        // SAFETY: Visibility, depth, and color SRVs remain readable throughout this bounded dispatch.
        unsafe {
            list.SetPipelineState(&self.pipeline);
            list.SetComputeRootShaderResourceView(8, radiance.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(5, output);
            list.Dispatch(self.size[0].div_ceil(8), self.size[1].div_ceil(8), 1);
        }
        Ok(())
    }
}
