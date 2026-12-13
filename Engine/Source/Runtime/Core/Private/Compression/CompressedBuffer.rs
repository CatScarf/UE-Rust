pub struct FCompressedBuffer<'a> {
    pub raw_size: usize,
    pub hash: [u8; 32],
    pub method: u8,
    blocks: Vec<(&'a [u8], usize)>,
}

impl<'a> FCompressedBuffer<'a> {
    /// Compute the reflected CRC of the network-order header and block table.
    pub fn header_crc(bytes: &[u8]) -> u32 {
        let mut crc = u32::MAX;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb88320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// Read a checked big-endian size from the fixed header.
    fn size(bytes: &[u8]) -> Result<usize, String> {
        let value = u64::from_be_bytes(
            bytes
                .try_into()
                .map_err(|e| format!("Malformed size: {e}"))?,
        );
        usize::try_from(value).map_err(|e| format!("Size outside address space: {e}"))
    }

    /// Validate the header, block spans and declared raw size before decoding.
    pub fn read(data: &'a [u8]) -> Result<Self, String> {
        let header = data
            .get(..64)
            .ok_or("Compressed buffer shorter than 64 bytes")?;
        let word = |p: usize| u32::from_be_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]);
        if word(0) != 0xb7756362 {
            return Err("Invalid compressed buffer signature".into());
        }
        let raw_size = Self::size(&header[16..24]).map_err(|e| format!("Raw size failed: {e}"))?;
        let stored = Self::size(&header[24..32]).map_err(|e| format!("Stored size failed: {e}"))?;
        if stored != data.len() {
            return Err(format!(
                "Expected {stored} compressed bytes, found {}",
                data.len()
            ));
        }
        let method = header[8];
        let hash = header[32..64]
            .try_into()
            .map_err(|e| format!("Content hash failed: {e}"))?;
        let count = word(12) as usize;
        if count == 0 || count > 1_048_576 {
            return Err(format!("Invalid block count {count}"));
        }
        let block_size = match method {
            0 if count == 1 => raw_size,
            3 | 4 if header[11] <= 31 => 1usize << header[11],
            _ => {
                return Err(format!(
                    "Unsupported compression method {method} or block layout"
                ));
            }
        };
        let table = if method == 0 { 64 } else { 64 + 4 * count };
        if table > stored || Self::header_crc(&data[8..table]) != word(4) {
            return Err("Compressed header CRC mismatch".into());
        }
        if method != 0 && raw_size.div_ceil(block_size) != count {
            return Err("Block count disagrees with raw length".into());
        }
        let mut blocks = Vec::with_capacity(count);
        let mut cursor = table;
        for index in 0..count {
            let size = (raw_size - index * block_size).min(block_size);
            let n = if method == 0 {
                size
            } else {
                word(64 + 4 * index) as usize
            };
            if n > stored - cursor || n > size || (n == 0 && size != 0) {
                return Err(format!("Invalid block {index} length {n}"));
            }
            blocks.push((&data[cursor..cursor + n], size));
            cursor += n;
        }
        if cursor != stored {
            return Err("Unclaimed compressed bytes".into());
        }
        Ok(Self {
            raw_size,
            hash,
            method,
            blocks,
        })
    }

    /// Reassemble independent blocks and verify the complete BLAKE3 digest.
    pub fn decompress(&self, limit: usize) -> Result<Vec<u8>, String> {
        if self.raw_size > limit {
            return Err(format!("Payload exceeds decode limit of {limit} bytes"));
        }
        let mut result = Vec::new();
        result
            .try_reserve_exact(self.raw_size)
            .map_err(|e| format!("Raw payload allocation failed: {e}"))?;
        for (i, &(bytes, size)) in self.blocks.iter().enumerate() {
            if bytes.len() == size {
                result.extend_from_slice(bytes);
            } else if self.method == 3 {
                let block = oodle_data_compression::decompress(bytes, size)
                    .map_err(|e| format!("Kraken block {i} failed: {e}"))?;
                result.extend_from_slice(&block);
            } else {
                return Err(format!(
                    "Unsupported compressed block method {}",
                    self.method
                ));
            }
        }
        if blake3::hash(&result).as_bytes() != &self.hash {
            return Err("Decoded content BLAKE3 mismatch".into());
        }
        Ok(result)
    }
}
