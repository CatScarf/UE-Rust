use std::collections::BTreeMap;

/// Serialized sample-track byte payload and deduplicated string/object tables matching UE 6 FSampleTrackMemoryData.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FSampleTrackMemoryData {
    pub buffer: Vec<u8>,
    pub names: Vec<String>,
    pub object_paths: Vec<String>,
}

/// Binary writer deduplicating names and object paths matching UE 6 FSampleTrackMemoryWriter.
pub struct FSampleTrackMemoryWriter<'a> {
    data: &'a mut FSampleTrackMemoryData,
    name_to_index: BTreeMap<String, i32>,
    object_to_index: BTreeMap<String, i32>,
}

impl<'a> FSampleTrackMemoryWriter<'a> {
    /// Construct a writer appending into `data`.
    pub fn new(data: &'a mut FSampleTrackMemoryData) -> Self {
        Self {
            data,
            name_to_index: BTreeMap::new(),
            object_to_index: BTreeMap::new(),
        }
    }

    /// Write a little-endian 32-bit signed integer.
    pub fn write_i32(&mut self, value: i32) {
        self.data.buffer.extend_from_slice(&value.to_le_bytes());
    }

    /// Write a little-endian 32-bit float.
    pub fn write_f32(&mut self, value: f32) {
        self.data.buffer.extend_from_slice(&value.to_le_bytes());
    }

    /// Write a UTF-8 string prefixed by its 32-bit byte length.
    pub fn write_string(&mut self, value: &str) {
        self.write_i32(value.len() as i32);
        self.data.buffer.extend_from_slice(value.as_bytes());
    }

    /// Intern a name in the name table and write its 32-bit index.
    pub fn write_name(&mut self, name: &str) {
        let idx = if let Some(&existing) = self.name_to_index.get(name) {
            existing
        } else if let Some(pos) = self.data.names.iter().position(|n| n == name) {
            let idx = pos as i32;
            self.name_to_index.insert(name.to_string(), idx);
            idx
        } else {
            let idx = self.data.names.len() as i32;
            self.data.names.push(name.to_string());
            self.name_to_index.insert(name.to_string(), idx);
            idx
        };
        self.write_i32(idx);
    }

    /// Intern an optional object path in the object table and write its 32-bit index (or -1).
    pub fn write_object_path(&mut self, path: Option<&str>) {
        let Some(p) = path else {
            self.write_i32(-1);
            return;
        };
        let idx = if let Some(&existing) = self.object_to_index.get(p) {
            existing
        } else if let Some(pos) = self.data.object_paths.iter().position(|o| o == p) {
            let idx = pos as i32;
            self.object_to_index.insert(p.to_string(), idx);
            idx
        } else {
            let idx = self.data.object_paths.len() as i32;
            self.data.object_paths.push(p.to_string());
            self.object_to_index.insert(p.to_string(), idx);
            idx
        };
        self.write_i32(idx);
    }
}

/// Binary reader reconstructing deduplicated names and object paths matching UE 6 FSampleTrackMemoryReader.
pub struct FSampleTrackMemoryReader<'a> {
    data: &'a FSampleTrackMemoryData,
    offset: usize,
}

impl<'a> FSampleTrackMemoryReader<'a> {
    /// Construct a reader positioned at the start of `data.buffer`.
    pub fn new(data: &'a FSampleTrackMemoryData) -> Self {
        Self { data, offset: 0 }
    }

    /// Read a little-endian 32-bit signed integer.
    pub fn read_i32(&mut self) -> Result<i32, String> {
        let bytes = self
            .data
            .buffer
            .get(self.offset..self.offset + 4)
            .ok_or_else(|| "FSampleTrackMemoryReader: unexpected EOF reading i32".to_string())?;
        self.offset += 4;
        let arr: [u8; 4] = bytes
            .try_into()
            .map_err(|_| "FSampleTrackMemoryReader: invalid i32 slice".to_string())?;
        Ok(i32::from_le_bytes(arr))
    }

    /// Read a little-endian 32-bit float.
    pub fn read_f32(&mut self) -> Result<f32, String> {
        let bytes = self
            .data
            .buffer
            .get(self.offset..self.offset + 4)
            .ok_or_else(|| "FSampleTrackMemoryReader: unexpected EOF reading f32".to_string())?;
        self.offset += 4;
        let arr: [u8; 4] = bytes
            .try_into()
            .map_err(|_| "FSampleTrackMemoryReader: invalid f32 slice".to_string())?;
        Ok(f32::from_le_bytes(arr))
    }

    /// Read a length-prefixed UTF-8 string.
    pub fn read_string(&mut self) -> Result<String, String> {
        let len = self.read_i32()?;
        if len < 0 {
            return Err("FSampleTrackMemoryReader: negative string length".to_string());
        }
        let end = self.offset.saturating_add(len as usize);
        let slice =
            self.data.buffer.get(self.offset..end).ok_or_else(|| {
                "FSampleTrackMemoryReader: unexpected EOF reading string".to_string()
            })?;
        self.offset = end;
        String::from_utf8(slice.to_vec())
            .map_err(|e| format!("FSampleTrackMemoryReader: invalid UTF-8 string: {e}"))
    }

    /// Read an interned name index and resolve it from `data.names`.
    pub fn read_name(&mut self) -> Result<String, String> {
        let idx = self.read_i32()?;
        if idx < 0 {
            return Err("FSampleTrackMemoryReader: negative name index".to_string());
        }
        self.data
            .names
            .get(idx as usize)
            .cloned()
            .ok_or_else(|| format!("FSampleTrackMemoryReader: invalid name index {idx}"))
    }

    /// Read an interned object path index (-1 yields None).
    pub fn read_object_path(&mut self) -> Result<Option<String>, String> {
        let idx = self.read_i32()?;
        if idx < 0 {
            return Ok(None);
        }
        self.data
            .object_paths
            .get(idx as usize)
            .cloned()
            .map(Some)
            .ok_or_else(|| format!("FSampleTrackMemoryReader: invalid object index {idx}"))
    }
}
