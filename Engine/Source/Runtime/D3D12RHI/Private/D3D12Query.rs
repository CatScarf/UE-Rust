use super::*;
use std::time::Duration;

type FProbeHeader = [[u32; 2]; super::screen_probe::HEADER_WORDS];
const COUNT: u32 = 11;
const BYTES: usize = COUNT as usize * size_of::<u64>();

pub(super) struct FD3D12QueryHeap {
    heap: ID3D12QueryHeap,
    results: ID3D12Resource,
    frequency: u64,
    used: u32,
    probes: Option<(ID3D12Resource, usize)>,
    probe_count: usize,
    uniform_count: usize,
}

impl FD3D12QueryHeap {
    /// Allocate a reusable timestamp range on the viewport's direct queue.
    pub(super) fn new(rhi: &FD3D12DynamicRHI) -> Result<Self, String> {
        let desc = D3D12_QUERY_HEAP_DESC {
            Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
            Count: COUNT,
            NodeMask: 0,
        };
        let mut heap = None;
        #[allow(unsafe_code)]
        // SAFETY: The direct queue is live and the query heap out parameter is initialized.
        let frequency = unsafe {
            rhi.device
                .CreateQueryHeap(&desc, &mut heap)
                .map_err(|e| format!("Create timestamp heap: {e}"))?;
            rhi.queue
                .GetTimestampFrequency()
                .map_err(|e| format!("Read timestamp frequency: {e}"))?
        };
        if frequency == 0 {
            return Err("Direct queue has zero timestamp frequency".into());
        }
        let results = rhi
            .buffer(BYTES, D3D12_HEAP_TYPE_READBACK)
            .map_err(|e| format!("Allocate timestamp results: {e}"))?;
        Ok(Self {
            heap: heap.ok_or("Missing timestamp heap")?,
            results,
            frequency,
            used: 0,
            probes: None,
            probe_count: 0,
            uniform_count: 0,
        })
    }

    /// Rewind a range returned by a completed frame.
    pub(super) fn reset(&mut self) {
        self.used = 0;
        self.probe_count = 0;
    }

    /// End a timestamp query at the next pass boundary.
    pub(super) fn stamp(&mut self, list: &ID3D12GraphicsCommandList) {
        assert!(self.used < COUNT);
        #[allow(unsafe_code)]
        // SAFETY: The timestamp index is in range and is written once on this direct list.
        unsafe {
            list.EndQuery(&self.heap, D3D12_QUERY_TYPE_TIMESTAMP, self.used)
        };
        self.used += 1;
    }

    /// Resolve the contiguous range after the backbuffer copy.
    pub(super) fn resolve(&self, list: &ID3D12GraphicsCommandList) {
        assert_eq!(self.used, COUNT);
        #[allow(unsafe_code)]
        // SAFETY: All slots were ended and the destination covers COUNT aligned u64 values.
        unsafe {
            list.ResolveQueryData(
                &self.heap,
                D3D12_QUERY_TYPE_TIMESTAMP,
                0,
                COUNT,
                &self.results,
                0,
            )
        };
    }

    /// Copy only raw receiver metadata when explicitly profiling the deferred gather.
    pub(super) fn resolve_probes(
        &mut self,
        rhi: &FD3D12DynamicRHI,
        list: &ID3D12GraphicsCommandList,
        raw: &ID3D12Resource,
        extent: [u32; 2],
    ) -> Result<(), String> {
        let atlas = FScreenProbeAtlas::new(extent, rhi.probe_resolution);
        let count = atlas.capacity;
        self.uniform_count = atlas.uniform;
        let bytes = count
            .checked_mul(size_of::<FProbeHeader>())
            .ok_or("Probe header overflow")?;
        if self
            .probes
            .as_ref()
            .is_none_or(|(_, capacity)| *capacity < bytes)
        {
            let buffer = rhi
                .buffer(bytes, D3D12_HEAP_TYPE_READBACK)
                .map_err(|e| format!("Allocate probe statistics: {e}"))?;
            self.probes = Some((buffer, bytes));
        }
        let (target, _) = self.probes.as_ref().ok_or("No probe readback buffer")?;
        FD3D12DynamicRHI::transition(
            list,
            raw,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        );
        #[allow(unsafe_code)]
        // SAFETY: The header prefix is within the active atlas and both buffers live through the fence.
        unsafe {
            list.CopyBufferRegion(target, 0, raw, 0, bytes as u64)
        };
        self.probe_count = count;
        Ok(())
    }

    /// Count actual history hits after the GPU finishes writing the raw atlas.
    fn probe_stats(&self) -> Result<(usize, usize, usize, u32), String> {
        if self.probe_count == 0 {
            return Ok((0, 0, 0, 0));
        }
        let (source, capacity) = self.probes.as_ref().ok_or("Missing probe readback")?;
        if self.probe_count > capacity / size_of::<FProbeHeader>() {
            return Err("Probe statistics out of bounds".into());
        }
        let mut ptr = std::ptr::null_mut();
        let mut visible = 0;
        let mut reused = 0;
        let mut oldest = 0;
        let mut adaptive = 0;
        #[allow(unsafe_code)]
        // SAFETY: The fence completed and each aligned probe header contains only plain integers.
        unsafe {
            source
                .Map(0, None, Some(&mut ptr))
                .map_err(|e| format!("Map probe headers: {e}"))?;
            let headers = std::slice::from_raw_parts(ptr.cast::<FProbeHeader>(), self.probe_count);
            for (index, header) in headers.iter().enumerate() {
                if header[3][1] != 0 {
                    visible += 1;
                    adaptive += usize::from(index >= self.uniform_count);
                    let age = header[5][1];
                    reused += usize::from(header[5][0] & 15 != 0);
                    oldest = oldest.max(age);
                }
            }
            source.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        Ok((visible, adaptive, reused, oldest))
    }

    /// Convert completed direct queue ticks to durations after the frame fence.
    pub(super) fn timings(
        &self,
        [scene_upload_bytes, slate_upload_bytes]: [usize; 2],
    ) -> Result<rhi::FGPUTimings, String> {
        let mut ptr = std::ptr::null_mut();
        let mut ticks = [0_u64; COUNT as usize];
        #[allow(unsafe_code)]
        // SAFETY: The caller waited on the submission fence and the readback covers all timestamp bytes.
        unsafe {
            self.results
                .Map(0, None, Some(&mut ptr))
                .map_err(|e| format!("Map timestamp results: {e}"))?;
            std::ptr::copy_nonoverlapping(ptr.cast::<u64>(), ticks.as_mut_ptr(), ticks.len());
            self.results.Unmap(0, Some(&D3D12_RANGE::default()));
        }
        if !ticks.is_sorted() {
            return Err(format!("Non-monotonic GPU timestamps: {ticks:?}"));
        }
        let elapsed = |i: usize| {
            Duration::from_secs_f64((ticks[i + 1] - ticks[i]) as f64 / self.frequency as f64)
        };
        let (visible_probes, adaptive_probes, reused_probes, oldest_probe) = self
            .probe_stats()
            .map_err(|e| format!("Read probe statistics: {e}"))?;
        Ok(rhi::FGPUTimings {
            visible_probes,
            adaptive_probes,
            reused_probes,
            oldest_probe,
            scene_upload_bytes,
            geometry_upload_bytes: 0,
            slate_upload_bytes,
            upload: elapsed(0),
            shadow_depth: elapsed(1),
            shadow_faces: 0,
            cached_shadow_faces: 0,
            base_pass: elapsed(2),
            screen_trace_history: false,
            probe_history: false,
            reflection_history: false,
            hardware_ray_tracing: false,
            acceleration_structure_built: false,
            probe_resolution: Default::default(),
            gather: elapsed(3),
            filter: elapsed(4),
            primary: elapsed(5) + elapsed(7),
            reflections: elapsed(6),
            composite: elapsed(8),
            readback: elapsed(9),
        })
    }
}
