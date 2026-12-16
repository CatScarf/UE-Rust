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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EPayloadAccessMode {
    Local,
    Referenced,
    Virtualized,
}

impl EPayloadAccessMode {
    /// Read the access byte used by both shared and per-entry trailer versions.
    fn read(ar: &mut FArchive<'_>) -> Result<Self, String> {
        match ar
            .take(1)
            .map_err(|e| format!("Read payload access mode: {e}"))?[0]
        {
            0 => Ok(Self::Local),
            1 => Ok(Self::Referenced),
            2 => Ok(Self::Virtualized),
            value => Err(format!("Unknown trailer access mode {value}")),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FLookupTableEntry {
    pub identifier: [u8; 20],
    pub offset_in_file: u64,
    pub compressed_size: u64,
    pub raw_size: u64,
    pub flags: u16,
    pub filter_flags: u16,
    pub access_mode: EPayloadAccessMode,
}

impl FLookupTableEntry {
    /// Preserve virtualized offsets until access mode has been decoded.
    fn read(
        ar: &mut FArchive<'_>,
        version: usize,
        legacy: Option<EPayloadAccessMode>,
    ) -> Result<Self, String> {
        let identifier = ar
            .take(20)
            .map_err(|e| format!("Payload identifier: {e}"))?
            .try_into()
            .map_err(|e| format!("Invalid hash width: {e}"))?;
        let offset_in_file = Self::word(ar).map_err(|e| format!("Payload offset: {e}"))?;
        let compressed_size = Self::word(ar).map_err(|e| format!("Stored size: {e}"))?;
        let raw_size = Self::word(ar).map_err(|e| format!("Uncompressed size: {e}"))?;
        let (flags, filter_flags) = if version >= 2 {
            let bytes = ar.take(4).map_err(|e| format!("Payload flags: {e}"))?;
            (
                u16::from_le_bytes([bytes[0], bytes[1]]),
                u16::from_le_bytes([bytes[2], bytes[3]]),
            )
        } else {
            (0, 0)
        };
        let access_mode = match legacy {
            Some(_) if offset_in_file == u64::MAX => EPayloadAccessMode::Virtualized,
            Some(mode) => mode,
            None => EPayloadAccessMode::read(ar).map_err(|e| format!("Payload location: {e}"))?,
        };
        if access_mode != EPayloadAccessMode::Virtualized && offset_in_file > i64::MAX as u64 {
            return Err(format!("Negative offset for {access_mode:?} payload"));
        }
        Ok(Self {
            identifier,
            offset_in_file,
            compressed_size,
            raw_size,
            flags,
            filter_flags,
            access_mode,
        })
    }

    /// Retain the full serialized range even when a payload lives outside the package.
    fn word(ar: &mut FArchive<'_>) -> Result<u64, String> {
        let bytes = ar.take(8).map_err(|e| format!("Read trailer word: {e}"))?;
        Ok(u64::from_le_bytes(
            bytes
                .try_into()
                .map_err(|e| format!("Decode trailer word: {e}"))?,
        ))
    }

    /// Check the compressed span before computing an address in the local payload section.
    fn local_range(&self, length: usize) -> Result<std::ops::Range<usize>, String> {
        if self.access_mode != EPayloadAccessMode::Local {
            return Err(format!(
                "Requested {:?} payload from local package",
                self.access_mode
            ));
        }
        let start =
            usize::try_from(self.offset_in_file).map_err(|e| format!("Local offset: {e}"))?;
        let size = usize::try_from(self.compressed_size).map_err(|e| format!("Local size: {e}"))?;
        let end = start
            .checked_add(size)
            .filter(|&n| n <= length)
            .ok_or_else(|| {
                format!("Local payload at {start} of size {size} exceeds {length} bytes")
            })?;
        Ok(start..end)
    }

    /// Validate the compressed header against the trailer before decompressing a selected payload.
    fn open<'a>(&self, data: &'a [u8]) -> Result<FCompressedBuffer<'a>, String> {
        let range = self
            .local_range(data.len())
            .map_err(|e| format!("Resolve payload: {e}"))?;
        let buffer = FCompressedBuffer::read(&data[range])
            .map_err(|e| format!("Read compressed payload: {e}"))?;
        if buffer.raw_size as u64 != self.raw_size || buffer.hash[..20] != self.identifier {
            return Err("Package trailer payload identity mismatch".into());
        }
        Ok(buffer)
    }
}

pub struct FPackageTrailerData<'a> {
    pub entries: Vec<FLookupTableEntry>,
    data: &'a [u8],
}

impl<'a> FPackageTrailerData<'a> {
    /// Locate an export by its content hash independently of trailer order and unrelated data.
    pub fn load_local_payload(&self, id: &[u8; 20]) -> Result<FCompressedBuffer<'a>, String> {
        let entry = self
            .entries
            .iter()
            .find(|entry| &entry.identifier == id)
            .ok_or("Payload identifier is absent from the package trailer")?;
        entry
            .open(self.data)
            .map_err(|e| format!("Load local trailer entry: {e}"))
    }

    /// Return resident payloads in their serialized table order.
    fn local_payloads(&self) -> Result<Vec<FCompressedBuffer<'a>>, String> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.access_mode == EPayloadAccessMode::Local)
            .map(|(index, e)| {
                e.open(self.data)
                    .map_err(|e| format!("Open local payload {index}: {e}"))
            })
            .collect()
    }
}

impl FPackageTrailer {
    /// Decode all three header layouts without materializing the compressed payloads.
    pub fn lookup(bytes: &[u8]) -> Result<Option<FPackageTrailerData<'_>>, String> {
        let Some(trailer) = Self::read(bytes).map_err(|e| format!("Read package footer: {e}"))?
        else {
            return Ok(None);
        };
        let body = &bytes[trailer.offset..bytes.len() - 20];
        let mut ar = FArchive::new(body);
        ar.seek(8).map_err(|e| format!("Trailer signature: {e}"))?;
        let version = ar
            .count("version")
            .map_err(|e| format!("Trailer version: {e}"))?;
        let stride = match version {
            0 => 44,
            1 => 45,
            2 => 49,
            _ => return Err(format!("Unsupported package trailer version {version}")),
        };
        let header = ar
            .count("header")
            .map_err(|e| format!("Trailer header size: {e}"))?;
        let size =
            FLookupTableEntry::word(&mut ar).map_err(|e| format!("Trailer data length: {e}"))?;
        let legacy = (version == 0)
            .then(|| EPayloadAccessMode::read(&mut ar))
            .transpose()
            .map_err(|e| format!("Legacy trailer: {e}"))?;
        let count = ar
            .count("payloads")
            .map_err(|e| format!("Trailer entry count: {e}"))?;
        let bytes_needed = count
            .checked_mul(stride)
            .and_then(|len| len.checked_add(ar.position))
            .ok_or("Trailer size overflow")?;
        if header != bytes_needed || header > body.len() || size != (body.len() - header) as u64 {
            return Err(format!(
                "Invalid trailer sizes for version {version} with {count} entries"
            ));
        }
        let data = &body[header..];
        let mut entries = Vec::with_capacity(count);
        for index in 0..count {
            let entry = FLookupTableEntry::read(&mut ar, version, legacy)
                .map_err(|e| format!("Trailer entry {index}: {e}"))?;
            if entry.access_mode == EPayloadAccessMode::Local {
                entry
                    .local_range(data.len())
                    .map_err(|e| format!("Trailer entry {index}: {e}"))?;
            }
            entries.push(entry);
        }
        Ok(Some(FPackageTrailerData { entries, data }))
    }

    /// Decode every resident payload while leaving referenced and virtualized entries external.
    pub fn local_payloads(bytes: &[u8]) -> Result<Vec<FCompressedBuffer<'_>>, String> {
        Self::lookup(bytes)
            .map_err(|e| format!("Load trailer table: {e}"))?
            .ok_or("No package trailer")?
            .local_payloads()
            .map_err(|e| format!("Read trailer contents: {e}"))
    }
}
