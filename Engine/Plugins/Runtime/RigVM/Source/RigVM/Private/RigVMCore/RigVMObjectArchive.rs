use crate::rig_vm_string_utils::{join_strings, split_string};
use crate::rig_vm_variant::FRigVMGuid;
use std::collections::BTreeMap;

const BASE64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Encode a byte slice into standard Base64 matching UE 6 FBase64::Encode.
fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let (chunks, rem) = input.as_chunks::<3>();
    for &[b0, b1, b2] in chunks {
        let n = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(BASE64_TABLE[((n >> 18) & 63) as usize] as char);
        out.push(BASE64_TABLE[((n >> 12) & 63) as usize] as char);
        out.push(BASE64_TABLE[((n >> 6) & 63) as usize] as char);
        out.push(BASE64_TABLE[(n & 63) as usize] as char);
    }
    match rem {
        [b0] => {
            let n = u32::from(*b0) << 16;
            out.push(BASE64_TABLE[((n >> 18) & 63) as usize] as char);
            out.push(BASE64_TABLE[((n >> 12) & 63) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [b0, b1] => {
            let n = (u32::from(*b0) << 16) | (u32::from(*b1) << 8);
            out.push(BASE64_TABLE[((n >> 18) & 63) as usize] as char);
            out.push(BASE64_TABLE[((n >> 12) & 63) as usize] as char);
            out.push(BASE64_TABLE[((n >> 6) & 63) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

/// Decode one Base64 ASCII character into a 6-bit value.
fn base64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decode a standard Base64 string into raw bytes matching UE 6 FBase64::Decode.
fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for &[c0, c1, c2, c3] in bytes.as_chunks::<4>().0 {
        let v0 = u32::from(base64_val(c0)?);
        let v1 = u32::from(base64_val(c1)?);
        if c2 == b'=' && c3 == b'=' {
            let n = (v0 << 18) | (v1 << 12);
            out.push(((n >> 16) & 0xFF) as u8);
        } else if c3 == b'=' {
            let v2 = u32::from(base64_val(c2)?);
            let n = (v0 << 18) | (v1 << 12) | (v2 << 6);
            out.push(((n >> 16) & 0xFF) as u8);
            out.push(((n >> 8) & 0xFF) as u8);
        } else {
            let v2 = u32::from(base64_val(c2)?);
            let v3 = u32::from(base64_val(c3)?);
            let n = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
            out.push(((n >> 16) & 0xFF) as u8);
            out.push(((n >> 8) & 0xFF) as u8);
            out.push((n & 0xFF) as u8);
        }
    }
    Some(out)
}

/// Parse a 32-hex-digit GUID string back into FRigVMGuid.
fn parse_guid_digits(text: &str) -> Option<FRigVMGuid> {
    if text.len() != 32 {
        return None;
    }
    let a = u32::from_str_radix(&text[0..8], 16).ok()?;
    let b = u32::from_str_radix(&text[8..16], 16).ok()?;
    let c = u32::from_str_radix(&text[16..24], 16).ok()?;
    let d = u32::from_str_radix(&text[24..32], 16).ok()?;
    Some(FRigVMGuid::new(a, b, c, d))
}

/// Binary object archive with version table and Base64 envelope matching UE 6 FRigVMObjectArchive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FRigVMObjectArchive {
    pub versions: BTreeMap<FRigVMGuid, i32>,
    pub buffer: Vec<u8>,
    pub uncompressed_size: i32,
    pub compressed_size: i32,
    pub is_compressed: bool,
}

impl Default for FRigVMObjectArchive {
    /// Construct an empty uncompressed object archive.
    fn default() -> Self {
        Self {
            versions: BTreeMap::new(),
            buffer: Vec::new(),
            uncompressed_size: -1,
            compressed_size: -1,
            is_compressed: false,
        }
    }
}

impl FRigVMObjectArchive {
    /// Reset archive buffer and compression state while retaining capacity.
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.is_compressed = false;
        self.compressed_size = -1;
        self.uncompressed_size = -1;
    }

    /// Empty archive buffer, version map, and compression state.
    pub fn empty(&mut self) {
        self.versions.clear();
        self.buffer.clear();
        self.buffer.shrink_to_fit();
        self.is_compressed = false;
        self.compressed_size = -1;
        self.uncompressed_size = -1;
    }

    /// Return true when the archive payload is empty.
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// Serialize the archive header, custom version list, and Base64 payload matching ToString.
    pub fn to_archive_string(&mut self) -> String {
        if self.is_empty() {
            return String::new();
        }
        self.uncompressed_size = self.buffer.len() as i32;
        let version_parts: Vec<String> = self
            .versions
            .iter()
            .map(|(guid, ver)| format!("{}={ver}", guid.to_digits()))
            .collect();
        let versions_str = join_strings(&version_parts, "|", None, None);
        let encoded = base64_encode(&self.buffer);
        format!(
            "{},{},{},Base64:{encoded}",
            self.compressed_size, self.uncompressed_size, versions_str
        )
    }

    /// Deserialize the archive header, custom versions, and Base64 payload matching SetFromString.
    pub fn set_from_string(&mut self, text: &str) -> bool {
        self.reset();
        self.versions.clear();
        let Some((header, data)) = text.split_once(':') else {
            self.reset();
            return false;
        };
        let parts: Vec<&str> = header.split(',').collect();
        if parts.len() != 4 || parts[3] != "Base64" {
            self.reset();
            return false;
        }
        let Ok(comp_size) = parts[0].parse::<i32>() else {
            self.reset();
            return false;
        };
        let Ok(uncomp_size) = parts[1].parse::<i32>() else {
            self.reset();
            return false;
        };
        self.compressed_size = comp_size;
        self.uncompressed_size = uncomp_size;
        if !parts[2].is_empty() {
            let mut version_entries = Vec::new();
            split_string(parts[2], "|", &mut version_entries);
            for entry in version_entries {
                let Some((guid_str, ver_str)) = entry.split_once('=') else {
                    self.reset();
                    return false;
                };
                let Some(guid) = parse_guid_digits(guid_str) else {
                    self.reset();
                    return false;
                };
                let Ok(ver) = ver_str.parse::<i32>() else {
                    self.reset();
                    return false;
                };
                self.versions.insert(guid, ver);
            }
        }
        let Some(decoded) = base64_decode(data) else {
            self.reset();
            return false;
        };
        self.buffer = decoded;
        self.is_compressed =
            self.compressed_size != -1 && self.compressed_size < self.uncompressed_size;
        true
    }
}

/// Tag constants matching UE 6 FRigVMObjectArchiveWriter framing markers.
pub const STORING_NULLPTR: u8 = 0;
pub const STORING_FULL_OBJECT: u8 = 1;
pub const STORING_ARCHIVE_LOCAL_PATH: u8 = 2;
pub const STORING_NAME_AS_STRING: u8 = 0;
pub const STORING_NAME_AS_OFFSET: u8 = 1;

/// Streaming writer with deduplicated name table matching UE 6 FRigVMObjectArchiveWriter.
pub struct FRigVMObjectArchiveWriter<'a> {
    archive: &'a mut FRigVMObjectArchive,
    offset: usize,
    name_to_offset: BTreeMap<String, i64>,
}

impl<'a> FRigVMObjectArchiveWriter<'a> {
    /// Attach a writer to an existing object archive at offset 0.
    pub fn new(archive: &'a mut FRigVMObjectArchive) -> Self {
        Self {
            archive,
            offset: 0,
            name_to_offset: BTreeMap::new(),
        }
    }

    /// Return the current write cursor offset in bytes.
    pub const fn tell(&self) -> usize {
        self.offset
    }

    /// Seek the write cursor to a byte offset.
    pub fn seek(&mut self, pos: usize) {
        self.offset = pos;
    }

    /// Write raw bytes at the current cursor, expanding the backing buffer as needed.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        let end = self.offset + bytes.len();
        if end > self.archive.buffer.len() {
            self.archive.buffer.resize(end, 0);
        }
        self.archive.buffer[self.offset..end].copy_from_slice(bytes);
        self.offset = end;
    }

    /// Write a deduplicated name using UE 6 offset back-references.
    pub fn write_name(&mut self, name: &str) {
        if let Some(&prev_offset) = self.name_to_offset.get(name) {
            self.write_bytes(&[STORING_NAME_AS_OFFSET]);
            self.write_bytes(&prev_offset.to_le_bytes());
        } else {
            let pos = self.offset as i64;
            self.name_to_offset.insert(name.to_string(), pos);
            self.write_bytes(&[STORING_NAME_AS_STRING]);
            let len = name.len() as u32;
            self.write_bytes(&len.to_le_bytes());
            self.write_bytes(name.as_bytes());
        }
    }
}

/// Streaming reader decoding deduplicated names matching UE 6 FRigVMObjectArchiveReader.
pub struct FRigVMObjectArchiveReader<'a> {
    archive: &'a FRigVMObjectArchive,
    offset: usize,
    offset_to_name: BTreeMap<i64, String>,
}

impl<'a> FRigVMObjectArchiveReader<'a> {
    /// Attach a reader to an existing object archive at offset 0.
    pub fn new(archive: &'a FRigVMObjectArchive) -> Self {
        Self {
            archive,
            offset: 0,
            offset_to_name: BTreeMap::new(),
        }
    }

    /// Read an exact byte slice from the current offset.
    pub fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], String> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| "Archive offset overflow".to_string())?;
        let slice = self
            .archive
            .buffer
            .get(self.offset..end)
            .ok_or_else(|| "Archive read out of bounds".to_string())?;
        self.offset = end;
        Ok(slice)
    }

    /// Read a deduplicated name previously written by FRigVMObjectArchiveWriter::write_name.
    pub fn read_name(&mut self) -> Result<String, String> {
        let start = self.offset as i64;
        let mode = self.read_bytes(1)?[0];
        if mode == STORING_NAME_AS_OFFSET {
            let raw = self.read_bytes(8)?;
            let mut arr = [0u8; 8];
            arr.copy_from_slice(raw);
            let ref_offset = i64::from_le_bytes(arr);
            self.offset_to_name
                .get(&ref_offset)
                .cloned()
                .ok_or_else(|| format!("Unknown archived name offset {ref_offset}"))
        } else if mode == STORING_NAME_AS_STRING {
            let len_raw = self.read_bytes(4)?;
            let mut len_arr = [0u8; 4];
            len_arr.copy_from_slice(len_raw);
            let len = u32::from_le_bytes(len_arr) as usize;
            let text_bytes = self.read_bytes(len)?;
            let name = String::from_utf8(text_bytes.to_vec())
                .map_err(|e| format!("Invalid UTF-8 archived name: {e}"))?;
            self.offset_to_name.insert(start, name.clone());
            Ok(name)
        } else {
            Err(format!("Invalid archived name mode {mode}"))
        }
    }
}
