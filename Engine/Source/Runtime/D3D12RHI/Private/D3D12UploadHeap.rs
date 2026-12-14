use super::{FD3D12Buffer, FD3D12DynamicRHI};
use rhi::{FRHISceneLayout, FRHIScenePart};
use std::{
    ops::Range,
    sync::{Arc, Weak},
};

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
        #[allow(unsafe_code)]
        // SAFETY: Arrays of four initialized f32 values have no padding and the borrow stays shared.
        unsafe {
            std::slice::from_raw_parts(rows.as_ptr().cast(), std::mem::size_of_val(rows))
        }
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
    /// Build changed destination ranges while preserving the order of the shader's source blocks.
    pub(super) fn write_scene(
        &mut self,
        headers: &[u8],
        layout: &FRHISceneLayout<'_>,
    ) -> Result<bool, String> {
        self.dirty.clear();
        let mut spans = Vec::with_capacity(layout.parts().len());
        let mut writes = Vec::new();
        let mut offset = 0;
        for (index, part) in layout.parts().iter().enumerate() {
            let (next, bytes) = FResidentSpan::resolve(part, headers, offset)
                .map_err(|e| format!("Scene block {index}: {e}"))?;
            let old = self
                .spans
                .get(index)
                .filter(|s| self.resident && s.destination == next.destination);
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
        let unchanged = writes.is_empty() && self.spans.len() == spans.len() && self.resident;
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
