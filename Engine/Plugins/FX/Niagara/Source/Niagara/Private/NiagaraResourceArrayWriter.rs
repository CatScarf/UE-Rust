/// Byte-array writer used to serialize Niagara resource data.
pub struct FNiagaraResourceArrayWriter<'a> {
    bytes: &'a mut Vec<u8>,
    offset: usize,
    archive_name: String,
    b_is_persistent: bool,
}

impl<'a> FNiagaraResourceArrayWriter<'a> {
    /// Create a writer over an external byte array.
    pub fn new(
        in_bytes: &'a mut Vec<u8>,
        b_in_is_persistent: bool,
        b_set_offset: bool,
        in_archive_name: &str,
    ) -> Self {
        let offset = if b_set_offset { in_bytes.len() } else { 0 };
        Self {
            bytes: in_bytes,
            offset,
            archive_name: in_archive_name.to_string(),
            b_is_persistent: b_in_is_persistent,
        }
    }

    /// Serialize bytes at the current offset, growing the array when necessary.
    pub fn serialize(&mut self, data: &[u8]) -> Result<(), String> {
        let end = self
            .offset
            .checked_add(data.len())
            .ok_or("Niagara resource writer offset overflow")?;
        if end > i32::MAX as usize {
            return Err("Niagara resource writer does not support data larger than 2GB".into());
        }
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        if !data.is_empty() {
            self.bytes[self.offset..end].copy_from_slice(data);
            self.offset = end;
        }
        Ok(())
    }

    /// Return the total byte-array size.
    pub fn total_size(&self) -> usize {
        self.bytes.len()
    }

    /// Return the diagnostics archive name.
    pub fn get_archive_name(&self) -> &str {
        "FNiagaraResourceArrayWriter"
    }

    /// Return the archive name supplied by the caller.
    pub fn get_source_archive_name(&self) -> &str {
        &self.archive_name
    }

    /// Return whether the writer was marked persistent.
    pub fn is_persistent(&self) -> bool {
        self.b_is_persistent
    }

    /// Return the current write offset.
    pub fn get_offset(&self) -> usize {
        self.offset
    }
}
