use super::*;
use rhi::FRHIBloomParameters;

const HALF: &str = "PostProcessing.SceneColor.HalfRes";

struct FLevel {
    extent: [u32; 2],
    scene: ID3D12Resource,
    horizontal: ID3D12Resource,
    vertical: ID3D12Resource,
}

pub(super) struct FBloomPass {
    pipeline: ID3D12PipelineState,
    levels: Vec<FLevel>,
}

#[derive(Clone, Copy)]
struct FInput<'a> {
    texture: &'a ID3D12Resource,
    extent: [u32; 2],
    name: &'a str,
}

struct FFilter<'a> {
    source: FInput<'a>,
    target: FInput<'a>,
    additive: Option<FInput<'a>>,
    mode: u32,
    kernel: [f32; 4],
    scale: f32,
}

/// Encode two bounded view dimensions in one root word.
fn pack([x, y]: [u32; 2]) -> u32 {
    x | (y << 16)
}

impl FBloomPass {
    /// Share the deferred descriptor layout with eye adaptation and tonemapping.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        shaders: &FShaderMap,
    ) -> Result<Self, String> {
        let pipeline = uav::compute_pso(device, root, &shaders.bloom)
            .map_err(|e| format!("Bloom pipeline: {e}"))?;
        Ok(Self {
            pipeline,
            levels: Vec::new(),
        })
    }

    /// Rebuild the pyramid only on a view resize or when first enabling bloom.
    pub(super) fn configure(
        rhi: &mut FD3D12DynamicRHI,
        settings: FRHIBloomParameters,
        extent: [u32; 2],
    ) -> Result<(), String> {
        if settings.stages > 6
            || settings.kernels.iter().flatten().any(|x| !x.is_finite())
            || !settings.threshold.is_finite()
            || !settings.filter_scale.is_finite()
        {
            return Err(format!("Invalid bloom controls {settings:?}"));
        }
        let mut size = extent.map(|n| n.div_ceil(2));
        if settings.stages == 0
            || rhi
                .eye
                .bloom
                .levels
                .first()
                .is_some_and(|l| l.extent == size)
        {
            return Ok(());
        }
        let mut levels = Vec::with_capacity(6);
        for mip in 0..6 {
            let bytes = (size[0] as usize * size[1] as usize * 4).next_multiple_of(8);
            let allocate = || {
                rhi.allocate_buffer(
                    bytes,
                    D3D12_HEAP_TYPE_DEFAULT,
                    D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                )
            };
            levels.push(FLevel {
                extent: size,
                scene: allocate().map_err(|e| format!("Bloom input level {mip}: {e}"))?,
                horizontal: allocate().map_err(|e| format!("Bloom horizontal level {mip}: {e}"))?,
                vertical: allocate().map_err(|e| format!("Bloom vertical level {mip}: {e}"))?,
            });
            size = size.map(|n| n.div_ceil(2));
        }
        rhi.eye.bloom.levels = levels;
        Ok(())
    }

    /// Bind a packed source, optional additive input and disjoint output for one compute pass.
    fn dispatch(
        &self,
        list: &ID3D12GraphicsCommandList,
        dump: &mut dump_gpu::FDump,
        filter: FFilter<'_>,
    ) -> Result<(), String> {
        let FFilter {
            source,
            target,
            additive,
            mode,
            kernel,
            scale,
        } = filter;
        let [r, g, b, size] = kernel;
        let radius = size * target.extent[0] as f32 * 0.005;
        let words = [
            pack(source.extent),
            pack(target.extent),
            additive.map_or(0, |x| pack(x.extent)),
            mode,
            r.to_bits(),
            g.to_bits(),
            b.to_bits(),
            radius.to_bits(),
            scale.to_bits(),
        ];
        let srv = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let uav = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        FD3D12DynamicRHI::transition(list, target.texture, D3D12_RESOURCE_STATE_COMMON, uav);
        let inputs = [
            source.name,
            additive.map_or("EyeAdaptationBuffer", |x| x.name),
        ];
        let count = if additive.is_some() || mode == 0 {
            2
        } else {
            1
        };
        dump.begin(
            &format!("PostProcessing/Bloom/{}", target.name),
            &inputs[..count],
        );
        #[allow(unsafe_code)]
        // SAFETY: The view owns all levels until the fence and each dispatch writes a unique level.
        unsafe {
            list.SetPipelineState(&self.pipeline);
            list.SetComputeRoot32BitConstants(14, 9, words.as_ptr().cast(), 0);
            list.SetComputeRootShaderResourceView(8, source.texture.GetGPUVirtualAddress());
            list.SetComputeRootShaderResourceView(
                11,
                additive.unwrap_or(source).texture.GetGPUVirtualAddress(),
            );
            list.SetComputeRootUnorderedAccessView(5, target.texture.GetGPUVirtualAddress());
            let pixels = target.extent[0] * target.extent[1];
            list.Dispatch(
                pixels.div_ceil(128).min(65535),
                pixels.div_ceil(128 * 65535),
                1,
            );
        }
        dump.end();
        dump.buffer(target.name, target.texture, "PF_FloatRGB", target.extent)
            .map_err(|e| format!("Capture {}: {e}", target.name))?;
        FD3D12DynamicRHI::transition(list, target.texture, uav, srv);
        Ok(())
    }

    /// Preserve the unthresholded half-resolution surface for histogram metering.
    fn pyramid<'a>(
        &'a self,
        list: &ID3D12GraphicsCommandList,
        dump: &mut dump_gpu::FDump,
        half: &'a ID3D12Resource,
        threshold: f32,
    ) -> Result<Vec<FInput<'a>>, String> {
        const NAMES: [&str; 6] = [
            "BloomSetup",
            "SceneDownsample4",
            "SceneDownsample8",
            "SceneDownsample16",
            "SceneDownsample32",
            "SceneDownsample64",
        ];
        let mut source = FInput {
            texture: half,
            extent: self.levels[0].extent,
            name: HALF,
        };
        let mut chain = Vec::with_capacity(6);
        for (i, level) in self.levels.iter().enumerate() {
            if i != 0 || threshold >= 0. {
                let target = FInput {
                    texture: &level.scene,
                    extent: level.extent,
                    name: NAMES[i],
                };
                self.dispatch(
                    list,
                    dump,
                    FFilter {
                        source,
                        target,
                        additive: None,
                        mode: u32::from(i != 0),
                        kernel: [0.; 4],
                        scale: threshold,
                    },
                )
                .map_err(|e| format!("Downsample level {i}: {e}"))?;
                source = target;
            }
            chain.push(source);
        }
        Ok(chain)
    }

    /// Accumulate stage tints from the smallest mip to the finest active bloom level.
    pub(super) fn apply(
        &self,
        list: &ID3D12GraphicsCommandList,
        dump: &mut dump_gpu::FDump,
        half: &ID3D12Resource,
        p: FRHIBloomParameters,
    ) -> Result<Option<&'static str>, String> {
        const X: [&str; 6] = [
            "BloomX", "BloomX1", "BloomX2", "BloomX3", "BloomX4", "BloomX5",
        ];
        const Y: [&str; 6] = [
            "BloomY", "BloomY1", "BloomY2", "BloomY3", "BloomY4", "BloomY5",
        ];
        let mut result = None;
        let mut output = None;
        if p.stages != 0 {
            let chain = self
                .pyramid(list, dump, half, p.threshold)
                .map_err(|e| format!("Bloom input pyramid: {e}"))?;
            for i in (6 - p.stages..6).rev() {
                let level = &self.levels[i];
                let kernel = p.kernels[i];
                if kernel[3] <= 0. {
                    continue;
                }
                let x = FInput {
                    texture: &level.horizontal,
                    extent: level.extent,
                    name: X[i],
                };
                let y = FInput {
                    texture: &level.vertical,
                    extent: level.extent,
                    name: Y[i],
                };
                self.dispatch(
                    list,
                    dump,
                    FFilter {
                        source: chain[i],
                        target: x,
                        additive: None,
                        mode: 2,
                        kernel,
                        scale: p.filter_scale,
                    },
                )
                .map_err(|e| format!("Horizontal bloom {i}: {e}"))?;
                self.dispatch(
                    list,
                    dump,
                    FFilter {
                        source: x,
                        target: y,
                        additive: result,
                        mode: 3,
                        kernel,
                        scale: p.filter_scale,
                    },
                )
                .map_err(|e| format!("Vertical bloom {i}: {e}"))?;
                result = Some(y);
                output = Some(Y[i]);
            }
        }
        let size = result.map_or(0, |x| pack(x.extent));
        #[allow(unsafe_code)]
        // SAFETY: The accumulated image or the fallback half scene remains readable through TonemapCS.
        unsafe {
            list.SetComputeRootShaderResourceView(
                11,
                result.map_or(half, |x| x.texture).GetGPUVirtualAddress(),
            );
            list.SetComputeRoot32BitConstant(14, size, 0);
        }
        Ok(output)
    }
}
