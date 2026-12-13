pub(super) struct Bits<'a> {
    bytes: &'a [u8],
    consumed: [usize; 2],
}

impl<'a> Bits<'a> {
    /// Read two MSB-first streams that approach each other from opposite ends.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            consumed: [0; 2],
        }
    }

    /// Consume an integer without crossing into the opposing byte stream.
    fn read(&mut self, side: usize, count: usize) -> Result<usize, String> {
        let mut value = 0;
        for _ in 0..count {
            let bit = self.consumed[side];
            let byte = bit / 8;
            if byte + self.consumed[1 - side].div_ceil(8) >= self.bytes.len() {
                return Err("Crossed offset stream boundary".into());
            }
            let pos = if side == 0 {
                byte
            } else {
                self.bytes.len() - 1 - byte
            };
            value = value * 2 + usize::from((self.bytes[pos] >> (7 - bit % 8)) & 1);
            self.consumed[side] += 1;
        }
        Ok(value)
    }

    /// Recover a bounded exponential Golomb value with a fixed low-bit suffix.
    fn code(&mut self, side: usize, order: usize) -> Result<usize, String> {
        let mut width = order;
        while self
            .read(side, 1)
            .map_err(|e| format!("Missing length prefix: {e}"))?
            == 0
        {
            width += 1;
            if width > 18 {
                return Err("Length exceeds chunk encoding".into());
            }
        }
        let rest = self
            .read(side, width)
            .map_err(|e| format!("Missing length suffix: {e}"))?;
        Ok((1 << width) + rest - (1 << order))
    }

    /// Expand near-match distances and extended packet lengths in stream order.
    pub fn unpack(
        mut self,
        offsets: &[u8],
        lengths: &[u8],
    ) -> Result<(Vec<usize>, Vec<usize>), String> {
        let extended = self
            .code(1, 0)
            .map_err(|e| format!("Excess count failed: {e}"))?;
        if extended != lengths.iter().filter(|&&b| b == 255).count() {
            return Err("Extended length count mismatch".into());
        }
        let mut distances = Vec::with_capacity(offsets.len());
        for (i, &byte) in offsets.iter().enumerate() {
            if byte >= 240 {
                return Err("Far offset encoding is unsupported".into());
            }
            let width = 4 + usize::from(byte >> 4);
            let value = self
                .read(i % 2, width)
                .map_err(|e| format!("Offset {i} failed: {e}"))?;
            distances.push(((1 << width) + value) * 16 + usize::from(byte & 15) - 248);
        }
        let mut sizes = Vec::with_capacity(lengths.len());
        let mut side = 0;
        for &byte in lengths {
            let mut n = usize::from(byte);
            if byte == 255 {
                n += self
                    .code(side, 6)
                    .map_err(|e| format!("Long packet length failed: {e}"))?;
                side = 1 - side;
            }
            sizes.push(n);
        }
        if self.consumed.iter().map(|n| n.div_ceil(8)).sum::<usize>() != self.bytes.len() {
            return Err("Unused offset data".into());
        }
        Ok((distances, sizes))
    }
}
