use super::{Reader, newlz_arrays_huff as huffman};

impl Reader<'_> {
    /// Read a stored or entropy-coded array, allowing one nested literal stream for RLE.
    pub(super) fn array(&mut self, name: &str, nested: bool) -> Result<Vec<u8>, String> {
        let first = *self
            .0
            .first()
            .ok_or_else(|| format!("Missing {name} header"))?;
        let short = first & 128 != 0;
        let kind = (first >> 4) & 7;
        let (size, packed) = match (kind, short) {
            (0, true) => {
                let b = self
                    .take(2)
                    .map_err(|e| format!("Short {name} header failed: {e}"))?;
                let n = usize::from(b[0] & 15) * 256 + usize::from(b[1]);
                (n, n)
            }
            (0, false) => {
                let n = self
                    .word()
                    .map_err(|e| format!("Stored {name} header failed: {e}"))?;
                (n, n)
            }
            (_, true) => {
                let h = self
                    .word()
                    .map_err(|e| format!("Compact {name} size failed: {e}"))?;
                let n = h & 1023;
                (n + 1 + ((h >> 10) & 1023), n)
            }
            (_, false) => {
                let b = self
                    .take(5)
                    .map_err(|e| format!("Long {name} header failed: {e}"))?;
                let value = b.iter().fold(0usize, |v, &x| v * 256 + usize::from(x));
                (((value >> 18) & 0x3ffff) + 1, value & 0x3ffff)
            }
        };
        if size > 262144 || (kind != 0 && (packed >= size || packed == 0)) {
            return Err(format!("Invalid {name} lengths {packed}/{size}"));
        }
        let bytes = self
            .take(packed)
            .map_err(|e| format!("Truncated {name} array: {e}"))?;
        match kind {
            0 => Ok(bytes.to_vec()),
            2 | 4 => huffman::decode(bytes, size, kind == 4)
                .map_err(|e| format!("{name} Huffman failed: {e}")),
            3 if !nested => super::newlz_arrays_rle::decode(bytes, size)
                .map_err(|e| format!("{name} RLE failed: {e}")),
            _ => Err(format!("Unsupported {name} coding {kind}")),
        }
    }
}
