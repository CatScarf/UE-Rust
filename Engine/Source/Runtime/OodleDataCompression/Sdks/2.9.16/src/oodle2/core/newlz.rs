mod newlz_arrays;
mod newlz_arrays_huff;
mod newlz_arrays_rle;
mod newlz_offsets;
use newlz_offsets::Bits;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    /// Consume exactly the requested bytes from the current compressed unit.
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (data, tail) = self
            .0
            .split_at_checked(n)
            .ok_or_else(|| format!("Need {n} bytes with {} remaining", self.0.len()))?;
        self.0 = tail;
        Ok(data)
    }

    /// Decode a three-byte big-endian length or control field.
    fn word(&mut self) -> Result<usize, String> {
        let b = self
            .take(3)
            .map_err(|e| format!("Missing 24-bit field: {e}"))?;
        Ok(usize::from(b[0]) * 65536 + usize::from(b[1]) * 256 + usize::from(b[2]))
    }

    /// Expand a sequence of packet literals, including distance-relative deltas.
    fn literals(
        &mut self,
        output: &mut Vec<u8>,
        distance: usize,
        n: usize,
        delta: bool,
    ) -> Result<(), String> {
        if delta && distance > output.len() {
            return Err("Literal reference precedes history".into());
        }
        let values = self
            .take(n)
            .map_err(|e| format!("Literal run failed: {e}"))?;
        for &v in values {
            let base = if delta {
                output[output.len() - distance]
            } else {
                0
            };
            output.push(base.wrapping_add(v));
        }
        Ok(())
    }

    /// Restore match history and overlapping runs within a bounded output chunk.
    fn chunk(&mut self, output: &mut Vec<u8>, end: usize, delta: bool) -> Result<(), String> {
        if output.is_empty() {
            if end < 8 {
                return Err("Short first chunk".into());
            }
            output.extend_from_slice(
                self.take(8)
                    .map_err(|e| format!("Missing literal seed: {e}"))?,
            );
        }
        let values = self
            .array("literal", false)
            .map_err(|e| format!("Literal decoding failed: {e}"))?;
        let mut literals = Reader(&values);
        let packets = self
            .array("packet", false)
            .map_err(|e| format!("Packet decoding failed: {e}"))?;
        let offsets = self
            .array("offset", false)
            .map_err(|e| format!("Offset decoding failed: {e}"))?;
        let lengths = self
            .array("length", false)
            .map_err(|e| format!("Length decoding failed: {e}"))?;
        let (distances, excesses) = Bits::new(self.0)
            .unpack(&offsets, &lengths)
            .map_err(|e| format!("Offset expansion failed: {e}"))?;
        let mut distances = distances.into_iter();
        let mut excesses = excesses.into_iter();
        let mut recent = [8; 4];
        for packet in packets {
            let mut literal_count = usize::from(packet & 3);
            let mut matched = 2 + usize::from(packet >> 2 & 15);
            let slot = usize::from(packet >> 6);
            if literal_count == 3 {
                literal_count += excesses.next().ok_or("Missing literal excess")?;
            }
            if matched == 17 {
                matched += excesses.next().ok_or("Missing match excess")?;
            }
            if literal_count + matched > end - output.len() {
                return Err("Packet overruns chunk".into());
            }
            literals
                .literals(output, recent[0], literal_count, delta)
                .map_err(|e| format!("Packet failed: {e}"))?;
            if slot == 3 {
                recent[3] = distances.next().ok_or("Missing match distance")?;
            }
            recent[..=slot].rotate_right(1);
            if recent[0] > output.len() {
                return Err(format!(
                    "Match distance {} exceeds {} bytes",
                    recent[0],
                    output.len()
                ));
            }
            for _ in 0..matched {
                output.push(output[output.len() - recent[0]]);
            }
        }
        if distances.next().is_some()
            || excesses.next().is_some()
            || literals.0.len() != end - output.len()
        {
            return Err("Packet streams did not finish together".into());
        }
        literals
            .literals(output, recent[0], end - output.len(), delta)
            .map_err(|e| format!("Trailing literals failed: {e}"))
    }
}

/// Decode one independent Kraken block from a versioned compressed buffer.
pub fn decompress(bytes: &[u8], raw: usize) -> Result<Vec<u8>, String> {
    if !(1..=262144).contains(&raw) {
        return Err(format!("Invalid independent block size {raw}"));
    }
    let mut source = Reader(bytes);
    let header = source
        .take(2)
        .map_err(|e| format!("Missing block header: {e}"))?;
    if header != [0x8c, 6] {
        return Err(format!("Unsupported Kraken block header {header:x?}"));
    }
    let packed = source
        .word()
        .map_err(|e| format!("Missing quantum length: {e}"))?;
    if packed == 0x7ffff {
        let [value] = source.0 else {
            return Err("Invalid single-symbol quantum payload".into());
        };
        return Ok(vec![*value; raw]);
    }
    if packed + 1 != source.0.len() {
        return Err("Quantum byte count mismatch".into());
    }
    let mut output = Vec::with_capacity(raw);
    while output.len() < raw {
        let start = output.len();
        let size = (raw - start).min(131072);
        if source.0.first().is_some_and(|b| *b < 128) {
            let array = source
                .array("chunk", false)
                .map_err(|e| format!("Entropy chunk {start} failed: {e}"))?;
            if array.len() != size {
                return Err(format!(
                    "Entropy chunk contains {} of {size} bytes",
                    array.len()
                ));
            }
            output.extend(array);
            continue;
        }
        let word = source
            .word()
            .map_err(|e| format!("Chunk {start} header failed: {e}"))?;
        let count = word & 0x7ffff;
        let mode = word >> 19;
        if !(16..=17).contains(&mode) || count > size {
            return Err(format!("Unsupported chunk mode {mode} or length {count}"));
        }
        let data = source
            .take(count)
            .map_err(|e| format!("Chunk {start} truncated: {e}"))?;
        if count == size && mode == 16 {
            output.extend_from_slice(data);
        } else {
            Reader(data)
                .chunk(&mut output, start + size, mode == 16)
                .map_err(|e| format!("Chunk {start} failed: {e}"))?;
        }
    }
    if !source.0.is_empty() {
        return Err("Extra bytes after Kraken chunk".into());
    }
    Ok(output)
}
