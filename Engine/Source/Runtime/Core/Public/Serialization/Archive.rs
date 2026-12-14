pub struct FArchive<'a> {
    bytes: &'a [u8],
    pub position: usize,
}

impl<'a> FArchive<'a> {
    /// Start at the first byte of a borrowed archive.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    /// Seek only within the current archive, including the end marker.
    pub fn seek(&mut self, offset: usize) -> Result<(), String> {
        if offset > self.bytes.len() {
            return Err(format!(
                "Offset {offset} exceeds {} bytes",
                self.bytes.len()
            ));
        }
        self.position = offset;
        Ok(())
    }

    /// Inspect the next byte without consuming a variable-length record delimiter.
    pub fn peek(&self) -> Result<u8, String> {
        self.bytes
            .get(self.position)
            .copied()
            .ok_or_else(|| format!("End of archive at {}", self.position))
    }

    /// Consume a bounded byte range without allocating.
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .position
            .checked_add(n)
            .ok_or("Archive offset overflow")?;
        let data = self
            .bytes
            .get(self.position..end)
            .ok_or_else(|| format!("Truncated range {}..{end}", self.position))?;
        self.position = end;
        Ok(data)
    }

    /// Decode a named signed 32-bit little-endian field.
    pub fn i32(&mut self, field: &str) -> Result<i32, String> {
        let data = self
            .take(4)
            .map_err(|e| format!("Failed to read {field}: {e}"))?;
        Ok(i32::from_le_bytes(
            data.try_into()
                .map_err(|e| format!("Invalid {field}: {e}"))?,
        ))
    }

    /// Read a nonnegative signed count or table offset.
    pub fn count(&mut self, field: &str) -> Result<usize, String> {
        let n = self
            .i32(field)
            .map_err(|e| format!("Count unavailable: {e}"))?;
        usize::try_from(n).map_err(|e| format!("Invalid {field} value {n}: {e}"))
    }

    /// Read a native GUID as four little-endian words.
    pub fn guid(&mut self) -> Result<[u32; 4], String> {
        let mut value = [0; 4];
        for field in &mut value {
            *field = self
                .i32("GUID word")
                .map_err(|e| format!("GUID failed: {e}"))? as u32;
        }
        Ok(value)
    }

    /// Decode finite double-precision coordinates from a persistent archive.
    pub fn doubles<const N: usize>(&mut self) -> Result<[f64; N], String> {
        let mut result = [0.; N];
        for (index, n) in result.iter_mut().enumerate() {
            let bytes = self
                .take(8)
                .map_err(|e| format!("Double {index} failed: {e}"))?;
            *n = f64::from_le_bytes(
                bytes
                    .try_into()
                    .map_err(|e| format!("Invalid double field: {e}"))?,
            );
            if !n.is_finite() {
                return Err(format!("Non-finite coordinate at index {index}"));
            }
        }
        Ok(result)
    }

    /// Read a 32-bit persistent boolean.
    pub fn boolean(&mut self) -> Result<bool, String> {
        match self
            .i32("boolean")
            .map_err(|e| format!("Boolean read failed: {e}"))?
        {
            0 => Ok(false),
            1 => Ok(true),
            n => Err(format!("Invalid boolean {n}")),
        }
    }

    /// Decode a length-prefixed ANSI or little-endian UTF-16 string.
    pub fn string(&mut self) -> Result<String, String> {
        let n = self
            .i32("FString length")
            .map_err(|e| format!("String prefix failed: {e}"))?;
        if n == 0 {
            return Ok(String::new());
        }
        if n > 0 {
            let bytes = self
                .take(n as usize)
                .map_err(|e| format!("Narrow string failed: {e}"))?;
            let contents = bytes.strip_suffix(&[0]).ok_or("Unterminated ANSI string")?;
            return Ok(contents.iter().copied().map(char::from).collect());
        }
        let bytes = self
            .take(n.unsigned_abs() as usize * 2)
            .map_err(|e| format!("Wide string failed: {e}"))?;
        let contents = bytes
            .strip_suffix(&[0, 0])
            .ok_or("Unterminated UTF-16 string")?;
        let units = contents
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes);
        char::decode_utf16(units)
            .collect::<Result<String, _>>()
            .map_err(|e| format!("Invalid UTF-16 string: {e}"))
    }
}
