use super::{FD3D12Buffer, FD3D12DynamicRHI};
use rhi::{FRHISceneLayout, FRHIScenePart};
use std::{
    ops::Range,
    sync::{Arc, Weak},
};

/// A checked upload borrows its source regions until the mapping is released.
pub(crate) struct FUploadHeap<'a, State> {
    resource: &'a super::ID3D12Resource,
    writes: &'a [(usize, &'a [u8])],
    state: State,
}

pub(crate) struct FWritable;
pub(crate) struct FValidated;

impl<'a> FUploadHeap<'a, FWritable> {
    /// Bind a scatter list before any CPU mapping is acquired.
    pub(crate) fn new(
        resource: &'a super::ID3D12Resource,
        writes: &'a [(usize, &'a [u8])],
    ) -> Self {
        Self {
            resource,
            writes,
            state: FWritable,
        }
    }

    /// Check every extent before accepting a batch for the upload heap.
    pub(crate) fn validate(self) -> Result<FUploadHeap<'a, FValidated>, String> {
        #[allow(unsafe_code)]
        // SAFETY: The borrowed resource remains live while its descriptor is queried.
        let capacity = unsafe { self.resource.GetDesc().Width };
        for &(start, source) in self.writes {
            if source.is_empty()
                || start
                    .checked_add(source.len())
                    .is_none_or(|end| end as u64 > capacity)
            {
                return Err(format!(
                    "Invalid upload of {} bytes at {start} into {capacity}",
                    source.len()
                ));
            }
        }
        Ok(FUploadHeap {
            resource: self.resource,
            writes: self.writes,
            state: FValidated,
        })
    }
}

impl FUploadHeap<'_, FValidated> {
    /// Finish all copies and unmap the resource before returning it to the queue.
    pub(crate) fn commit(self) -> Result<(), String> {
        let Self {
            resource,
            writes,
            state: FValidated,
        } = self;
        if writes.is_empty() {
            return Ok(());
        }
        let mut ptr = std::ptr::null_mut();
        #[allow(unsafe_code)]
        // SAFETY: Validation bounded every write and the fenced resource stays mapped for this loop.
        unsafe {
            resource
                .Map(0, Some(&super::D3D12_RANGE::default()), Some(&mut ptr))
                .map_err(|e| format!("Map checked upload: {e}"))?;
            for &(offset, src) in writes {
                std::ptr::copy_nonoverlapping(
                    src.as_ptr(),
                    ptr.cast::<u8>().add(offset),
                    src.len(),
                );
            }
            resource.Unmap(0, None);
        }
        Ok(())
    }
}

enum FSource {
    Header(Range<usize>),
    Mesh(Weak<()>),
    Mips(Weak<Vec<[f32; 4]>>, usize),
}

pub(super) struct FResidentSpan {
    destination: Range<usize>,
    source: FSource,
}

impl FResidentSpan {
    /// Match the original allocation and subresource without dereferencing a previous frame.
    fn same_resource(&self, next: &Self) -> bool {
        if self.destination != next.destination {
            return false;
        }
        match (&self.source, &next.source) {
            (FSource::Mesh(a), FSource::Mesh(b)) => a.ptr_eq(b),
            (FSource::Mips(a, x), FSource::Mips(b, y)) => x == y && a.ptr_eq(b),
            _ => false,
        }
    }

    /// Expose the native little-endian float4 storage without changing packed texture bits.
    fn texels(rows: &[[f32; 4]]) -> &[u8] {
        render_core::render_graph_parameter::FRDGUploadData::new(rows).bytes()
    }

    /// Resolve a source range and retain only its weak identity or header offset.
    fn resolve<'a>(
        part: &'a FRHIScenePart<'_>,
        headers: &'a [u8],
        offset: usize,
    ) -> Result<(Self, &'a [u8]), String> {
        let (source, bytes) = match part {
            FRHIScenePart::Parameters(range) => {
                let data = headers
                    .get(range.clone())
                    .ok_or("View constants exceed header storage")?;
                (FSource::Header(range.clone()), data)
            }
            FRHIScenePart::Geometry(data) => (FSource::Mesh(data.revision()), data.bytes()),
            FRHIScenePart::Mips { allocation, rows } => {
                let tail = allocation
                    .get(rows.clone())
                    .ok_or("Missing resident texture levels")?;
                (
                    FSource::Mips(Arc::downgrade(allocation), rows.start),
                    Self::texels(tail),
                )
            }
        };
        let end = offset
            .checked_add(bytes.len())
            .ok_or("Destination overflow")?;
        Ok((
            Self {
                source,
                destination: offset..end,
            },
            bytes,
        ))
    }
}

impl FD3D12Buffer {
    /// Transfer only the immutable layout and keep the old device allocation alive until retirement.
    pub(super) fn inherit_scene(&mut self, old: Self) {
        let Some(last) = old.spans.last() else { return };
        self.previous = Some(super::FResidentTransfer {
            source: old.device,
            bytes: last.destination.end,
        });
        self.spans = old.spans;
        self.shadow = old.shadow;
        self.resident = true;
    }

    /// Build changed destination ranges while preserving the order of the shader's source blocks.
    pub(super) fn write_scene(
        &mut self,
        headers: &[u8],
        layout: &FRHISceneLayout<'_>,
    ) -> Result<bool, String> {
        self.dirty.clear();
        if !self.resident {
            self.previous = None;
        }
        let mut spans = Vec::with_capacity(layout.parts().len());
        let mut writes = Vec::new();
        let mut offset = 0;
        for (index, part) in layout.parts().iter().enumerate() {
            let (next, bytes) = FResidentSpan::resolve(part, headers, offset)
                .map_err(|e| format!("Scene block {index}: {e}"))?;
            let old = self
                .spans
                .get(index)
                .filter(|s| self.resident && s.destination.start == next.destination.start);
            if let Some(FResidentSpan {
                source: FSource::Header(range),
                ..
            }) = old
                && matches!(next.source, FSource::Header(_))
            {
                let previous = self
                    .shadow
                    .get(range.clone())
                    .ok_or("Previous header outside shadow")?;
                for (page, chunk) in bytes.chunks(4096).enumerate() {
                    let start = 4096 * page;
                    if previous.get(start..start + chunk.len()) != Some(chunk) {
                        writes.push((offset + start, chunk));
                    }
                }
            } else if !old.is_some_and(|s| s.same_resource(&next)) {
                writes.push((offset, bytes));
            }
            offset = next.destination.end;
            spans.push(next);
        }
        if offset != layout.byte_count() || offset > self.capacity {
            return Err(format!("Invalid scene end {offset}"));
        }
        let unchanged = self.previous.is_none()
            && writes.is_empty()
            && self.spans.len() == spans.len()
            && self.resident
            && self
                .spans
                .iter()
                .zip(&spans)
                .all(|(old, new)| old.destination == new.destination);
        if !writes.is_empty() {
            self.resident = false;
            FD3D12DynamicRHI::upload_regions(&self.upload, &writes)
                .map_err(|e| format!("Write scene regions: {e}"))?;
            for &(start, data) in &writes {
                let end = start + data.len();
                if let Some(last) = self.dirty.last_mut()
                    && last.end == start
                {
                    last.end = end;
                } else {
                    self.dirty.push(start..end);
                }
            }
        }
        self.shadow.clear();
        self.shadow.extend_from_slice(headers);
        self.spans = spans;
        Ok(unchanged)
    }
}
