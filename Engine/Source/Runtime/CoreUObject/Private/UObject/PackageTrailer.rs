use ue_core::{archive::FArchive, compressed::FCompressedBuffer};
pub struct FPackageTrailer {
    pub offset: usize,
}

impl FPackageTrailer {
    /// Find a native package trailer from its fixed-size footer.
    pub fn read(bytes: &[u8]) -> Result<Option<Self>, String> {
        if !bytes.ends_with(&0x9e2a83c1u32.to_le_bytes()) {
            return Err("Missing end-of-package marker".into());
        }
        let Some(footer) = bytes.last_chunk::<20>() else {
            return Err("Incomplete footer".into());
        };
        if !footer.starts_with(&0x29bfca045138de76u64.to_le_bytes()) {
            return Ok(None);
        }
        let raw = footer[8..16]
            .try_into()
            .map_err(|e| format!("Trailer length failed: {e}"))?;
        let length = usize::try_from(u64::from_le_bytes(raw))
            .map_err(|e| format!("Trailer too large: {e}"))?;
        let offset = bytes
            .len()
            .checked_sub(length)
            .ok_or("Trailer exceeds file size")?;
        if length < 48 || !bytes[offset..].starts_with(&0xd1c43b2e80a5f697u64.to_le_bytes()) {
            return Err("Invalid package trailer header".into());
        }
        Ok(Some(Self { offset }))
    }
}

impl FPackageTrailer {
    /// Resolve local payload ranges in a current UE package without scanning for byte signatures.
    pub fn local_payloads(bytes: &[u8]) -> Result<Vec<FCompressedBuffer<'_>>, String> {
        let trailer = Self::read(bytes)
            .map_err(|e| format!("Trailer footer failed: {e}"))?
            .ok_or("No package trailer")?;
        let body = &bytes[trailer.offset..bytes.len() - 20];
        let mut ar = FArchive::new(body);
        ar.seek(8)
            .map_err(|e| format!("Trailer signature failed: {e}"))?;
        let version = ar
            .count("version")
            .map_err(|e| format!("Trailer version failed: {e}"))?;
        if version != 2 {
            return Err(format!("Unsupported package trailer version {version}"));
        }
        let head = ar
            .count("header")
            .map_err(|e| format!("Header size failed: {e}"))?;
        let size = Self::size(&mut ar).map_err(|e| format!("Payload size failed: {e}"))?;
        let count = ar
            .count("payloads")
            .map_err(|e| format!("Payload count failed: {e}"))?;
        if head != 28 + count * 49 || head > body.len() || size != body.len() - head {
            return Err("Trailer size mismatch".into());
        }
        let data = &body[head..];
        let mut buffers = Vec::new();
        for index in 0..count {
            let id = ar
                .take(20)
                .map_err(|e| format!("Payload {index} ID failed: {e}"))?;
            let offset =
                Self::size(&mut ar).map_err(|e| format!("Payload {index} offset failed: {e}"))?;
            let stored =
                Self::size(&mut ar).map_err(|e| format!("Payload {index} size failed: {e}"))?;
            let raw =
                Self::size(&mut ar).map_err(|e| format!("Payload {index} raw size failed: {e}"))?;
            let mode = ar
                .take(5)
                .map_err(|e| format!("Payload {index} flags failed: {e}"))?[4];
            if mode == 1 || mode == 2 {
                continue;
            }
            if mode != 0 || offset > size || stored > size - offset {
                return Err(format!("Invalid local payload {index}"));
            }
            let buffer = FCompressedBuffer::read(&data[offset..offset + stored])
                .map_err(|e| format!("Payload {index} failed: {e}"))?;
            if buffer.raw_size != raw || &buffer.hash[..20] != id {
                return Err(format!("Payload {index} identity mismatch"));
            }
            buffers.push(buffer);
        }
        Ok(buffers)
    }

    /// Decode a little-endian trailer offset or byte count.
    fn size(ar: &mut FArchive<'_>) -> Result<usize, String> {
        let data = ar
            .take(8)
            .map_err(|e| format!("Trailer field truncated: {e}"))?;
        let raw = u64::from_le_bytes(
            data.try_into()
                .map_err(|e| format!("Trailer integer failed: {e}"))?,
        );
        usize::try_from(raw).map_err(|e| format!("Trailer field exceeds address space: {e}"))
    }
}
