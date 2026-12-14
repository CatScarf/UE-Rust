use flate2::{Decompress, FlushDecompress, Status};
use std::borrow::Cow;
use ue_core::archive::FArchive;

const AT_END: u32 = 1;
const ZLIB: u32 = 1 << 1;
const INLINE: u32 = 1 << 6;
const FORCE_NOT_INLINE: u32 = 1 << 9;
const SIZE_64: u32 = 1 << 13;
const PACKAGE_TAG: u64 = 0x9e2a83c1;

pub struct FByteBulkData;
impl FByteBulkData {
    /// Resolve the package-relative or inline byte range without reading beyond the supplied archive.
    pub fn read<'a>(
        input: &mut FArchive<'a>,
        file: &'a [u8],
        base: usize,
        limit: usize,
    ) -> Result<Cow<'a, [u8]>, String> {
        let flags = input
            .i32("bulk flags")
            .map_err(|e| format!("Read payload flags: {e}"))? as u32;
        if flags & !(AT_END | ZLIB | INLINE | SIZE_64 | FORCE_NOT_INLINE) != 0
            || flags & (AT_END | INLINE) == (AT_END | INLINE)
            || flags & FORCE_NOT_INLINE != 0 && flags & AT_END == 0
        {
            return Err(format!("Unsupported byte bulk flags {flags:#x}"));
        }
        let size = |ar: &mut FArchive<'_>, label: &str| -> Result<usize, String> {
            if flags & SIZE_64 != 0 {
                Self::word(ar).map_err(|e| format!("Read large {label}: {e}"))
            } else {
                let n = ar
                    .i32("bulk count")
                    .map_err(|e| format!("Read {label}: {e}"))?;
                usize::try_from(n).map_err(|e| format!("Negative {label}: {e}"))
            }
        };
        let count = size(input, "element count").map_err(|e| format!("Bulk elements: {e}"))?;
        let stored = size(input, "disk size").map_err(|e| format!("Bulk bytes: {e}"))?;
        let raw = input.take(8).map_err(|e| format!("Bulk offset: {e}"))?;
        let offset = i64::from_le_bytes(raw.try_into().map_err(|e| format!("Offset width: {e}"))?);
        if count > limit {
            return Err(format!("Bulk data needs {count} bytes, limit is {limit}"));
        }
        if count == 0 && stored == 0 {
            return Ok(Cow::Borrowed(&[]));
        }
        let bytes = if flags & AT_END != 0 {
            let relative =
                usize::try_from(offset).map_err(|e| format!("Negative bulk offset: {e}"))?;
            let start = base.checked_add(relative).ok_or("Bulk start overflow")?;
            let end = start.checked_add(stored).ok_or("Bulk end overflow")?;
            file.get(start..end)
                .ok_or_else(|| format!("Bulk data {start}..{end} exceeds package"))?
        } else {
            input
                .take(stored)
                .map_err(|e| format!("Read inline bulk data: {e}"))?
        };
        if flags & ZLIB != 0 {
            return Self::inflate(bytes, count)
                .map(Cow::Owned)
                .map_err(|e| format!("Inflate byte bulk: {e}"));
        }
        if count != stored {
            return Err(format!(
                "Raw byte count {count} differs from stored {stored}"
            ));
        }
        Ok(Cow::Borrowed(bytes))
    }

    /// Decode a little-endian archive compression size.
    fn word(ar: &mut FArchive<'_>) -> Result<usize, String> {
        let raw = ar
            .take(8)
            .map_err(|e| format!("Read compressed size: {e}"))?;
        let value = u64::from_le_bytes(raw.try_into().map_err(|e| format!("Size width: {e}"))?);
        usize::try_from(value).map_err(|e| format!("Size {value} exceeds address space: {e}"))
    }

    /// Validate the compressed archive envelope before allocating its destination.
    fn inflate(bytes: &[u8], expected: usize) -> Result<Vec<u8>, String> {
        let mut input = FArchive::new(bytes);
        let magic = Self::word(&mut input).map_err(|e| format!("Read compression tag: {e}"))?;
        if magic as u64 != PACKAGE_TAG {
            return Err(format!("Unknown compression tag {magic:#x}"));
        }
        let width = Self::word(&mut input).map_err(|e| format!("Read chunk size: {e}"))?;
        let width = if width as u64 == PACKAGE_TAG {
            128 * 1024
        } else {
            width
        };
        let compressed =
            Self::word(&mut input).map_err(|e| format!("Read compressed total: {e}"))?;
        let raw = Self::word(&mut input).map_err(|e| format!("Read decoded total: {e}"))?;
        if raw != expected || width == 0 || raw == 0 {
            return Err(format!(
                "Invalid compressed layout {raw}/{expected} with chunk size {width}"
            ));
        }
        let chunks = raw.div_ceil(width);
        let table_size = chunks.checked_mul(16).ok_or("Chunk table overflow")?;
        let mut table = FArchive::new(
            input
                .take(table_size)
                .map_err(|e| format!("Chunk table: {e}"))?,
        );
        if bytes.len() - input.position != compressed {
            return Err("Compressed stream size mismatch".into());
        }
        let mut out = vec![0; raw];
        for (index, destination) in out.chunks_mut(width).enumerate() {
            let size = Self::word(&mut table).map_err(|e| format!("Chunk {index} length: {e}"))?;
            let count =
                Self::word(&mut table).map_err(|e| format!("Chunk {index} inflated size: {e}"))?;
            if count != destination.len() {
                return Err(format!("Unexpected output size {count} at chunk {index}"));
            }
            let src = input
                .take(size)
                .map_err(|e| format!("Chunk {index} bytes: {e}"))?;
            let mut decoder = Decompress::new(true);
            let status = decoder
                .decompress(src, destination, FlushDecompress::Finish)
                .map_err(|e| format!("Zlib chunk {index}: {e}"))?;
            if status != Status::StreamEnd
                || decoder.total_in() != size as u64
                || decoder.total_out() != count as u64
            {
                return Err(format!("Incomplete zlib chunk {index}"));
            }
        }
        if input.position != bytes.len() {
            return Err("Unconsumed compressed data".into());
        }
        Ok(out)
    }
}
