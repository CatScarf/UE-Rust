use super::*;
use std::time::Duration;

const COUNT: u32 = 10;
const BYTES: usize = COUNT as usize * size_of::<u64>();

pub(super) struct FD3D12QueryHeap {
    heap: ID3D12QueryHeap,
    results: ID3D12Resource,
    frequency: u64,
    used: u32,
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
        })
    }

    /// Rewind a range returned by a completed frame.
    pub(super) fn reset(&mut self) {
        self.used = 0;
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
        Ok(rhi::FGPUTimings {
            scene_upload_bytes,
            geometry_upload_bytes: 0,
            slate_upload_bytes,
            upload: elapsed(0),
            base_pass: elapsed(1),
            gather: elapsed(2),
            filter: elapsed(3),
            primary: elapsed(4) + elapsed(6),
            reflections: elapsed(5),
            composite: elapsed(7),
            readback: elapsed(8),
        })
    }
}
