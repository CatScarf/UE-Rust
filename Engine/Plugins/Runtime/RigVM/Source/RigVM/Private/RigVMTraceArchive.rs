use std::collections::BTreeMap;

/// Header metadata prefixing a RigVM RewindDebugger trace buffer matching FRigVMTraceArchive::FHeader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FRigVMTraceArchiveHeader {
    pub is_compressed: bool,
    pub uncompressed_size: i32,
    pub compressed_size: i32,
    pub num_versions: i32,
    pub versions_offset: i64,
}

impl Default for FRigVMTraceArchiveHeader {
    /// Construct an empty uncompressed trace header with -1 sentinels.
    fn default() -> Self {
        Self {
            is_compressed: false,
            uncompressed_size: -1,
            compressed_size: -1,
            num_versions: -1,
            versions_offset: -1,
        }
    }
}

/// Trace archive buffer matching UE 6 FRigVMTraceArchive.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigVMTraceArchive {
    pub header: FRigVMTraceArchiveHeader,
    pub payload: Vec<u8>,
}

impl FRigVMTraceArchive {
    /// Create an empty trace archive.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear payload while keeping header reset to defaults.
    pub fn reset(&mut self) {
        self.payload.clear();
        self.header = FRigVMTraceArchiveHeader::default();
    }

    /// Empty payload and release heap capacity.
    pub fn empty(&mut self) {
        self.payload.clear();
        self.payload.shrink_to_fit();
        self.header = FRigVMTraceArchiveHeader::default();
    }

    /// Return true when no payload bytes have been written.
    pub fn is_payload_empty(&self) -> bool {
        self.payload.is_empty()
    }

    /// Return the payload byte count.
    pub fn payload_len(&self) -> usize {
        self.payload.len()
    }
}

/// Streaming trace writer with string/name offset deduplication matching FRigVMTraceArchiveWriter.
pub struct FRigVMTraceArchiveWriter<'a> {
    archive: &'a mut FRigVMTraceArchive,
    offset: usize,
    name_to_offset: BTreeMap<String, i64>,
    object_id_map: BTreeMap<u64, u64>,
}

impl<'a> FRigVMTraceArchiveWriter<'a> {
    const STORING_STRING_AS_STRING: u8 = 0;
    const STORING_STRING_AS_OFFSET: u8 = 1;

    /// Attach a writer to an existing trace archive.
    pub fn new(archive: &'a mut FRigVMTraceArchive) -> Self {
        Self {
            archive,
            offset: 0,
            name_to_offset: BTreeMap::new(),
            object_id_map: BTreeMap::new(),
        }
    }

    /// Return current write offset in bytes.
    pub const fn tell(&self) -> usize {
        self.offset
    }

    /// Seek to an explicit payload byte offset.
    pub fn seek(&mut self, pos: usize) {
        self.offset = pos;
    }

    /// Write raw bytes at the current offset.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        let end = self.offset + bytes.len();
        if end > self.archive.payload.len() {
            self.archive.payload.resize(end, 0);
        }
        self.archive.payload[self.offset..end].copy_from_slice(bytes);
        self.offset = end;
        self.archive.header.uncompressed_size = self.archive.payload.len() as i32;
    }

    /// Write a deduplicated name or string token.
    pub fn write_name(&mut self, name: &str) {
        if let Some(&prev) = self.name_to_offset.get(name) {
            self.write_bytes(&[Self::STORING_STRING_AS_OFFSET]);
            self.write_bytes(&prev.to_le_bytes());
        } else {
            let pos = self.offset as i64;
            self.name_to_offset.insert(name.to_string(), pos);
            self.write_bytes(&[Self::STORING_STRING_AS_STRING]);
            let len = name.len() as u32;
            self.write_bytes(&len.to_le_bytes());
            self.write_bytes(name.as_bytes());
        }
    }

    /// Write an object reference identifier.
    pub fn write_object_id(&mut self, object_id: u64) {
        self.object_id_map.insert(object_id, object_id);
        self.write_bytes(&object_id.to_le_bytes());
    }
}

/// Streaming trace reader matching UE 6 FRigVMTraceArchiveReader.
pub struct FRigVMTraceArchiveReader<'a> {
    archive: &'a FRigVMTraceArchive,
    offset: usize,
    offset_to_name: BTreeMap<i64, String>,
}

impl<'a> FRigVMTraceArchiveReader<'a> {
    const STORING_STRING_AS_STRING: u8 = 0;
    const STORING_STRING_AS_OFFSET: u8 = 1;

    /// Attach a reader to an existing trace archive.
    pub fn new(archive: &'a FRigVMTraceArchive) -> Self {
        Self {
            archive,
            offset: 0,
            offset_to_name: BTreeMap::new(),
        }
    }

    /// Read an exact byte slice from the trace payload.
    pub fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| "Trace archive offset overflow".to_string())?;
        let slice = self
            .archive
            .payload
            .get(self.offset..end)
            .ok_or_else(|| "Trace archive read out of bounds".to_string())?;
        self.offset = end;
        Ok(slice)
    }

    /// Read a deduplicated name previously written by FRigVMTraceArchiveWriter.
    pub fn read_name(&mut self) -> Result<String, String> {
        let pos = self.offset as i64;
        let tag = self.read_bytes(1)?[0];
        if tag == Self::STORING_STRING_AS_OFFSET {
            let raw = self.read_bytes(8)?;
            let mut arr = [0u8; 8];
            arr.copy_from_slice(raw);
            let prev = i64::from_le_bytes(arr);
            self.offset_to_name
                .get(&prev)
                .cloned()
                .ok_or_else(|| format!("Unknown trace name offset {prev}"))
        } else if tag == Self::STORING_STRING_AS_STRING {
            let raw_len = self.read_bytes(4)?;
            let mut arr = [0u8; 4];
            arr.copy_from_slice(raw_len);
            let len = u32::from_le_bytes(arr) as usize;
            let data = self.read_bytes(len)?;
            let name = String::from_utf8(data.to_vec())
                .map_err(|e| format!("Invalid UTF-8 trace name: {e}"))?;
            self.offset_to_name.insert(pos, name.clone());
            Ok(name)
        } else {
            Err(format!("Invalid trace name tag {tag}"))
        }
    }

    /// Read a 64-bit object reference identifier.
    pub fn read_object_id(&mut self) -> Result<u64, String> {
        let raw = self.read_bytes(8)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(raw);
        Ok(u64::from_le_bytes(arr))
    }
}
