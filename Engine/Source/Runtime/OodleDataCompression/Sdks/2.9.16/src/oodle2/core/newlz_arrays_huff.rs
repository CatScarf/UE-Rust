struct Header<'a> {
    data: &'a [u8],
    bit: usize,
}

impl Header<'_> {
    /// Read a most-significant-bit-first field from the codebook.
    fn bits(&mut self, width: usize) -> Result<usize, String> {
        let mut value = 0;
        for _ in 0..width {
            let byte = self
                .data
                .get(self.bit / 8)
                .ok_or_else(|| format!("Codebook truncated at bit {}", self.bit))?;
            value = value * 2 + usize::from(byte >> (7 - self.bit % 8) & 1);
            self.bit += 1;
        }
        Ok(value)
    }

    /// Count zero bits up to a bounded unary delimiter.
    fn unary(&mut self) -> Result<usize, String> {
        for n in 0..=22 {
            if self
                .bits(1)
                .map_err(|e| format!("Missing unary bit: {e}"))?
                == 1
            {
                return Ok(n);
            }
        }
        Err("Oversized unary prefix".into())
    }

    /// Read a truncated binary count for the alternating runs of alphabet symbols.
    fn runs(&mut self, n: usize) -> Result<usize, String> {
        if n == 256 {
            return Ok(0);
        }
        let limit = 2 * n.min(257 - n);
        let width = (limit - 1).ilog2() as usize;
        let boundary = (2 << width) - limit;
        let prefix = self
            .bits(width)
            .map_err(|e| format!("Run count failed: {e}"))?;
        if prefix < boundary {
            return Ok(prefix);
        }
        let extra = self
            .bits(1)
            .map_err(|e| format!("Run count suffix failed: {e}"))?;
        Ok(prefix * 2 + extra - boundary)
    }

    /// Restore the list of present symbols from interleaved skip and inclusion counts.
    fn symbols(&mut self, n: usize, prefixes: &[usize]) -> Result<Vec<u8>, String> {
        let mut active = prefixes.len().is_multiple_of(2);
        let mut next = 0;
        let mut symbols = Vec::with_capacity(n);
        for &prefix in prefixes {
            let width = prefix + usize::from(!active);
            if width > 8 {
                return Err("Invalid alphabet span".into());
            }
            let tail = self
                .bits(width)
                .map_err(|e| format!("Alphabet span failed: {e}"))?;
            let end = next + (1 << width) + tail - usize::from(!active);
            if end > 256 {
                return Err("Alphabet exceeds byte range".into());
            }
            if active {
                symbols.extend((next..end).map(|v| v as u8));
            }
            active = !active;
            next = end;
        }
        if symbols.len() >= n || next + n - symbols.len() > 256 {
            return Err("Inconsistent alphabet count".into());
        }
        symbols.extend((next..next + n - symbols.len()).map(|v| v as u8));
        Ok(symbols)
    }

    /// Recover a bounded length from a signed Rice residual.
    fn length(prediction: i32, value: usize) -> Result<(usize, i32), String> {
        let delta = (value >> 1) as i32 ^ -((value & 1) as i32);
        let length = prediction + delta;
        if !(1..=11).contains(&length) {
            return Err(format!("Invalid Huffman length {length}"));
        }
        Ok((length as usize, delta))
    }

    /// Decode the split Rice prefixes, residuals and sparse symbol map.
    fn split(&mut self) -> Result<Vec<(usize, u8)>, String> {
        let k = self
            .bits(2)
            .map_err(|e| format!("Rice order failed: {e}"))?;
        let n = self
            .bits(8)
            .map_err(|e| format!("Alphabet size failed: {e}"))?
            + 1;
        if n < 2 {
            return Err("Split alphabet too small".into());
        }
        let spans = self
            .runs(n)
            .map_err(|e| format!("Alphabet layout failed: {e}"))?;
        let mut unary = Vec::with_capacity(n + spans);
        for i in 0..n + spans {
            unary.push(
                self.unary()
                    .map_err(|e| format!("Code prefix {i} failed: {e}"))?,
            );
        }
        let mut state = 34;
        let mut lengths = Vec::with_capacity(n);
        for &prefix in &unary[..n] {
            let low = self
                .bits(k)
                .map_err(|e| format!("Rice remainder failed: {e}"))?;
            let (length, delta) = Self::length(state / 4, (prefix << k) | low)
                .map_err(|e| format!("Code {} failed: {e}", lengths.len()))?;
            lengths.push(length);
            state += delta;
        }
        let alphabet = self
            .symbols(n, &unary[n..])
            .map_err(|e| format!("Alphabet failed: {e}"))?;
        Ok(lengths.into_iter().zip(alphabet).collect())
    }

    /// Decode the explicit short alphabet in stream order.
    fn explicit(&mut self) -> Result<Vec<(usize, u8)>, String> {
        let count = self
            .bits(8)
            .map_err(|e| format!("Symbol count failed: {e}"))?;
        if count == 0 {
            return Err("Empty alphabet".into());
        }
        let width = if count > 1 {
            self.bits(3)
                .map_err(|e| format!("Length width failed: {e}"))?
        } else {
            0
        };
        if width > 4 {
            return Err("Invalid length width".into());
        }
        let mut result = Vec::with_capacity(count);
        let mut seen = [false; 256];
        for i in 0..count {
            let symbol = self
                .bits(8)
                .map_err(|e| format!("Symbol {i} failed: {e}"))?;
            let length = self
                .bits(width)
                .map_err(|e| format!("Length {i} failed: {e}"))?
                + 1;
            if seen[symbol] || length > 11 {
                return Err("Invalid explicit code".into());
            }
            seen[symbol] = true;
            result.push((length, symbol as u8));
        }
        Ok(result)
    }

    /// Decode alternating alphabet runs with interleaved Rice residuals.
    fn dense(&mut self) -> Result<Vec<(usize, u8)>, String> {
        let k = self
            .bits(2)
            .map_err(|e| format!("Dense Rice order failed: {e}"))?;
        let mut present = self
            .bits(1)
            .map_err(|e| format!("Initial run flag failed: {e}"))?
            != 0;
        let mut result = Vec::new();
        let mut symbol = 0;
        let mut state = 32;
        while symbol < 256 {
            let width = self.unary().map_err(|e| format!("Dense run failed: {e}"))? + 1;
            if width > 8 {
                return Err("Excessive dense run".into());
            }
            let end = symbol
                + (1 << width)
                + self
                    .bits(width)
                    .map_err(|e| format!("Dense run length failed: {e}"))?
                - 1;
            if end > 256 {
                return Err("Dense alphabet overflow".into());
            }
            if present {
                for i in symbol..end {
                    let prefix = self
                        .unary()
                        .map_err(|e| format!("Dense prefix failed: {e}"))?;
                    let low = self
                        .bits(k)
                        .map_err(|e| format!("Dense suffix failed: {e}"))?;
                    let (length, _) = Self::length((state + 2) / 4, (prefix << k) | low)
                        .map_err(|e| format!("Dense code {i} failed: {e}"))?;
                    result.push((length, i as u8));
                    state = (3 * state + 2) / 4 + length as i32;
                }
            }
            symbol = end;
            present = !present;
        }
        Ok(result)
    }
}

struct Stream<'a> {
    data: &'a [u8],
    back: bool,
    bit: usize,
}

impl Stream<'_> {
    /// Peek eleven low bits from the selected end and consume one canonical code.
    fn next(&mut self, table: &[(u8, u8); 2048]) -> Result<u8, String> {
        let mut word = 0usize;
        for i in 0..3 {
            let p = self.bit / 8 + i;
            if p >= self.data.len() {
                break;
            }
            let idx = if self.back {
                self.data.len() - 1 - p
            } else {
                p
            };
            word |= usize::from(self.data[idx]) << (8 * i);
        }
        let code = (word >> (self.bit % 8)) & 2047;
        let (len, value) = table[code];
        self.bit += usize::from(len);
        if self.bit > self.data.len() * 8 {
            return Err("Huffman bitstream truncated".into());
        }
        Ok(value)
    }
}

/// Interleave the three symbol streams and require their byte boundaries to meet.
fn triple(data: &[u8], out: &mut [u8], table: &[(u8, u8); 2048]) -> Result<(), String> {
    let (header, body) = data
        .split_first_chunk::<2>()
        .ok_or("Missing Huffman stream boundary")?;
    let (first, rest) = body
        .split_at_checked(u16::from_le_bytes(*header) as usize)
        .ok_or("Invalid Huffman stream boundary")?;
    let mut streams = [
        Stream {
            data: first,
            back: false,
            bit: 0,
        },
        Stream {
            data: rest,
            back: true,
            bit: 0,
        },
        Stream {
            data: rest,
            back: false,
            bit: 0,
        },
    ];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = streams[i % 3]
            .next(table)
            .map_err(|e| format!("Symbol {i} failed: {e}"))?;
    }
    let [a, b, c] = streams.map(|s| s.bit.div_ceil(8));
    if a != first.len() || b + c != rest.len() {
        return Err(format!(
            "Huffman streams consumed {a}, {b}+{c}, expected {}, {}",
            first.len(),
            rest.len()
        ));
    }
    Ok(())
}

/// Expand a canonical codebook into a bounded low-bit lookup table and decode the array.
pub(super) fn decode(data: &[u8], size: usize, six: bool) -> Result<Vec<u8>, String> {
    let mut h = Header { data, bit: 0 };
    let mut codes = match h
        .bits(2)
        .map_err(|e| format!("Missing coding selector: {e}"))?
    {
        0 => h.explicit(),
        1 => h.dense(),
        2 => h.split(),
        _ => return Err("Reserved Huffman table".into()),
    }
    .map_err(|e| format!("Invalid Huffman table: {e}"))?;
    let payload = &data[h.bit.div_ceil(8)..];
    if let [(_, symbol)] = codes.as_slice()
        && payload.is_empty()
    {
        return Ok(vec![*symbol; size]);
    }
    codes.sort_by_key(|&(length, _)| length);
    let mut table = [(0, 0); 2048];
    let mut pos = 0;
    for (length, symbol) in codes {
        let end = pos + (2048 >> length);
        if end > 2048 {
            return Err("Oversubscribed Huffman code".into());
        }
        for prefix in pos..end {
            table[(prefix as u16).reverse_bits() as usize >> 5] = (length as u8, symbol);
        }
        pos = end;
    }
    if pos != 2048 {
        return Err("Incomplete Huffman code".into());
    }
    let mut out = vec![0; size];
    if six {
        let ([a, b, c], payload) = payload
            .split_first_chunk::<3>()
            .ok_or("Missing Huffman half size")?;
        let cut = u32::from_le_bytes([*a, *b, *c, 0]) as usize;
        let (left, right) = payload
            .split_at_checked(cut)
            .ok_or("Huffman half exceeds input")?;
        let (lo, hi) = out.split_at_mut(size.div_ceil(2));
        triple(left, lo, &table).map_err(|e| format!("First triplet failed: {e}"))?;
        triple(right, hi, &table).map_err(|e| format!("Second triplet failed: {e}"))?;
    } else {
        triple(payload, &mut out, &table).map_err(|e| format!("Triplet failed: {e}"))?;
    }
    Ok(out)
}
