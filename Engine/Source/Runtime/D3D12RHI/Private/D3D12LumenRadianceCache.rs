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
    storage: Option<(ID3D12Resource, usize)>,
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
    pub(super) fn prepare(
        &mut self,
        device: &ID3D12Device,
        grid: FScreenProbeAtlas,
    ) -> Result<(), String> {
        if grid.capacity - grid.uniform >= 1 << 24 {
            return Err(format!(
                "Adaptive probe index overflow for {:?}",
                grid.tiles
            ));
        }
        let bytes = (WORDS as usize + grid.capacity) * 8;
        if self
            .storage
            .as_ref()
            .is_none_or(|(_, capacity)| *capacity < bytes)
        {
            self.storage = Some((
                FD3D12DynamicRHI::commit_buffer(
                    device,
                    bytes,
                    D3D12_HEAP_TYPE_DEFAULT,
                    D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_COMMON,
                )
                .map_err(|e| format!("Allocate {PROBES} radiance probes: {e}"))?,
                bytes,
            ));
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
        let (storage, _) = self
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
            let placement_groups = [(grid.uniform as u32).div_ceil(64), 1];
            let stages = [
                (
                    0u32,
                    "Scene/Lumen/RadianceCache/Prepare",
                    &["PreviousEyeAdaptationBuffer"][..],
                    [
                        CELLS
                            .max((grid.capacity - grid.uniform) as u32)
                            .div_ceil(64),
                        1,
                    ],
                ),
                (
                    11u32,
                    "Scene/Lumen/ScreenProbeGather/AdaptivePlacementMark",
                    &["GBufferA", "SceneDepth", "PrimitiveId"][..],
                    placement_groups,
                ),
                (
                    12u32,
                    "Scene/Lumen/ScreenProbeGather/AdaptivePlacementSpawn",
                    &[
                        "AdaptiveProbePlacementMask",
                        "GBufferA",
                        "SceneDepth",
                        "PrimitiveId",
                    ][..],
                    placement_groups,
                ),
                (
                    13u32,
                    "Scene/Lumen/ScreenProbeGather/CompactAdaptivePlacement",
                    &["AdaptiveProbeSpawnMask"][..],
                    [1, 1],
                ),
                (
                    1u32,
                    "Scene/Lumen/RadianceCache/MarkRadianceProbes",
                    &[
                        "GBufferA",
                        "GBufferB",
                        "SceneDepth",
                        "PrimitiveId",
                        "AdaptiveScreenProbeData",
                    ][..],
                    grid.dispatch(true),
                ),
                (
                    2u32,
                    "Scene/Lumen/RadianceCache/UpdateCacheForUsedProbes",
                    &["MarkedRadianceProbes"][..],
                    [PROBES.div_ceil(64), 1],
                ),
                (
                    3u32,
                    "Scene/Lumen/RadianceCache/AllocateUsedProbes",
                    &["RetainedRadianceProbes"][..],
                    [CELLS.div_ceil(64), 1],
                ),
                (
                    4u32,
                    "Scene/Lumen/RadianceCache/BuildPriorityHistogram",
                    &["RadianceCacheAllocation"][..],
                    [PROBES.div_ceil(64), 1],
                ),
                (
                    5u32,
                    "Scene/Lumen/RadianceCache/SelectMaxPriorityBucket",
                    &["PriorityHistogram"][..],
                    [1, 1],
                ),
                (
                    9u32,
                    "Scene/Lumen/RadianceCache/RankTraceBlock",
                    &["MaxUpdateBucket"][..],
                    [TRACE_BLOCKS, 1],
                ),
                (
                    10u32,
                    "Scene/Lumen/RadianceCache/ScanTraceBlocks",
                    &["TraceBlockCosts"][..],
                    [1, 1],
                ),
                (
                    6u32,
                    "Scene/Lumen/RadianceCache/AllocateProbeTraces",
                    if schedule.ordered {
                        &["MaxUpdateBucket", "TraceBlockPrefixes"][..]
                    } else {
                        &["MaxUpdateBucket"][..]
                    },
                    [PROBES.div_ceil(64), 1],
                ),
                (
                    7u32,
                    "Scene/Lumen/RadianceCache/TraceProbes",
                    &["ProbeTraceCost", "ShadowDepthAtlas"][..],
                    [SIDE * SIDE / 64, PROBES],
                ),
                (
                    8u32,
                    "Scene/Lumen/RadianceCache/FilterProbes",
                    &["RadianceCacheSource"][..],
                    [SIDE * SIDE / 64, PROBES],
                ),
            ];
            for (phase, event, inputs, groups) in stages {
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
                if let 11..=13 = phase {
                    let name = match phase {
                        11 => "AdaptiveProbePlacementMask",
                        12 => "AdaptiveProbeSpawnMask",
                        _ => "AdaptiveScreenProbeData",
                    };
                    dump.placement(name, storage, WORDS as u64 * 8, grid)
                        .map_err(|e| format!("Read back {event}: {e}"))?;
                    continue;
                }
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
