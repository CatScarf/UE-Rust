use super::*;

const RESOLUTION: u32 = 48;
const CLIPMAPS: u32 = 4;
const CELLS: u32 = RESOLUTION.pow(3) * CLIPMAPS;
const PROBES: u32 = 4096;
const SIDE: u32 = 32;
const HEADER: u32 = 2 + CELLS + 5 * PROBES + 16 + 2;
const RAW: u32 = HEADER + PROBES * SIDE * SIDE;
const WORDS: u32 = RAW + PROBES * SIDE * SIDE;

pub(super) struct FTraceSchedule {
    pub budget: u32,
    pub ordered: bool,
}

const TRACE_BLOCKS: u32 = CELLS / 128;
const _: () =
    assert!(CELLS.is_multiple_of(128 * 64) && TRACE_BLOCKS <= PROBES && PROBES * 4 < 65536);

pub(super) struct FRadianceCache {
    pipeline: ID3D12PipelineState,
    storage: Option<ID3D12Resource>,
}

impl FRadianceCache {
    /// Create the compute permutation for adapters without inline traversal.
    pub(super) fn new(
        device: &ID3D12Device,
        root: &ID3D12RootSignature,
        shaders: &FShaderMap,
    ) -> Result<Self, String> {
        let pipeline = uav::compute_pso(device, root, &shaders.radiance_cache)
            .map_err(|e| format!("Create world probe update pipeline: {e}"))?;
        Ok(Self {
            pipeline,
            storage: None,
        })
    }

    /// Allocate persistent storage only for views using deferred probe gathering.
    pub(super) fn prepare(&mut self, device: &ID3D12Device) -> Result<(), String> {
        if self.storage.is_none() {
            self.storage = Some(
                FD3D12DynamicRHI::commit_buffer(
                    device,
                    WORDS as usize * 8,
                    D3D12_HEAP_TYPE_DEFAULT,
                    D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_COMMON,
                )
                .map_err(|e| format!("Allocate {PROBES} radiance probes: {e}"))?,
            );
        }
        Ok(())
    }

    /// Record cache allocation and tracing before the screen probe path dispatch.
    pub(super) fn record(
        &self,
        list: &ID3D12GraphicsCommandList,
        inline: Option<&ID3D12PipelineState>,
        mut dimensions: [u32; 8],
        grid: FScreenProbeAtlas,
        schedule: FTraceSchedule,
        dump: &mut dump_gpu::FDump,
    ) -> Result<(), String> {
        let storage = self
            .storage
            .as_ref()
            .ok_or("Missing radiance cache storage")?;
        FD3D12DynamicRHI::transition(
            list,
            storage,
            D3D12_RESOURCE_STATE_COMMON,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        );
        #[allow(unsafe_code)]
        // SAFETY: The cache allocation covers every clipmap and trace tile until the graphics fence completes.
        unsafe {
            list.SetPipelineState(inline.unwrap_or(&self.pipeline));
            list.SetComputeRootUnorderedAccessView(5, storage.GetGPUVirtualAddress());
            let stages = [
                (
                    "Scene/Lumen/RadianceCache/Prepare",
                    &["PreviousEyeAdaptationBuffer"][..],
                    [CELLS.div_ceil(64), 1],
                ),
                (
                    "Scene/Lumen/RadianceCache/MarkRadianceProbes",
                    &["GBufferA", "GBufferB", "SceneDepth", "PrimitiveId"][..],
                    grid.dispatch(true),
                ),
                (
                    "Scene/Lumen/RadianceCache/UpdateCacheForUsedProbes",
                    &["MarkedRadianceProbes"][..],
                    [PROBES.div_ceil(64), 1],
                ),
                (
                    "Scene/Lumen/RadianceCache/AllocateUsedProbes",
                    &["RetainedRadianceProbes"][..],
                    [CELLS.div_ceil(64), 1],
                ),
                (
                    "Scene/Lumen/RadianceCache/BuildPriorityHistogram",
                    &["RadianceCacheAllocation"][..],
                    [PROBES.div_ceil(64), 1],
                ),
                (
                    "Scene/Lumen/RadianceCache/SelectMaxPriorityBucket",
                    &["PriorityHistogram"][..],
                    [1, 1],
                ),
                (
                    "Scene/Lumen/RadianceCache/RankTraceBlock",
                    &["MaxUpdateBucket"][..],
                    [TRACE_BLOCKS, 1],
                ),
                (
                    "Scene/Lumen/RadianceCache/ScanTraceBlocks",
                    &["TraceBlockCosts"][..],
                    [1, 1],
                ),
                (
                    "Scene/Lumen/RadianceCache/AllocateProbeTraces",
                    if schedule.ordered {
                        &["MaxUpdateBucket", "TraceBlockPrefixes"][..]
                    } else {
                        &["MaxUpdateBucket"][..]
                    },
                    [PROBES.div_ceil(64), 1],
                ),
                (
                    "Scene/Lumen/RadianceCache/TraceProbes",
                    &["ProbeTraceCost", "ShadowDepthAtlas"][..],
                    [SIDE * SIDE / 64, PROBES],
                ),
                (
                    "Scene/Lumen/RadianceCache/FilterProbes",
                    &["RadianceCacheSource"][..],
                    [SIDE * SIDE / 64, PROBES],
                ),
            ];
            for (phase, (event, inputs, groups)) in
                [0, 1, 2, 3, 4, 5, 9, 10, 6, 7, 8].into_iter().zip(stages)
            {
                if !schedule.ordered && matches!(phase, 9 | 10) {
                    continue;
                }
                dimensions[7] = grid.filter_flags(false)
                    | (u32::from(schedule.ordered) << 15)
                    | (phase << 16)
                    | (schedule.budget.min(PROBES - 1) << 20);
                list.SetComputeRoot32BitConstants(4, 8, dimensions.as_ptr().cast(), 0);
                dump.begin(event, inputs);
                list.Dispatch(groups[0], groups[1], 1);
                dump.end();
                list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER::default()),
                    },
                    ..Default::default()
                }]);
                let (name, words) = match phase {
                    0 => ("RadianceCacheState", 2),
                    1 => ("MarkedRadianceProbes", HEADER),
                    2 => ("RetainedRadianceProbes", HEADER),
                    3 => ("RadianceCacheAllocation", HEADER),
                    4 => ("PriorityHistogram", HEADER),
                    5 => ("MaxUpdateBucket", HEADER),
                    9 => ("TraceBlockCosts", HEADER),
                    10 => ("TraceBlockPrefixes", HEADER),
                    6 => ("ProbeTraceCost", HEADER),
                    7 => ("RadianceCacheSource", RAW),
                    _ => ("RadianceCache", WORDS),
                };
                dump.buffer(name, storage, "RadianceCache", [words, 1])
                    .map_err(|e| format!("Read back {event}: {e}"))?;
            }
            FD3D12DynamicRHI::transition(
                list,
                storage,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            );
            list.SetComputeRootShaderResourceView(8, storage.GetGPUVirtualAddress());
        }
        Ok(())
    }
}
