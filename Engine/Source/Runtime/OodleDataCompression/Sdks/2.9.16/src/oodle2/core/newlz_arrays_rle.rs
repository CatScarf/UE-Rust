use super::Reader;

/// Expand backward run packets against forward literals with a mutable fill byte.
pub(super) fn decode(data: &[u8], size: usize) -> Result<Vec<u8>, String> {
    if let [value] = data {
        return Ok(vec![*value; size]);
    }
    let mut nested;
    let mut input = if let Some(rest) = data.strip_prefix(&[0]) {
        rest
    } else {
        let mut stream = Reader(data);
        nested = stream
            .array("RLE literals", true)
            .map_err(|e| format!("Nested stream failed: {e}"))?;
        nested.extend_from_slice(stream.0);
        &nested
    };
    let mut out = Vec::with_capacity(size);
    let mut fill = 0;
    while let Some((&tag, rest)) = input.split_last() {
        input = rest;
        let (literals, repeats) = match tag {
            1 => {
                let (&byte, tail) = input.split_first().ok_or("Missing run value")?;
                input = tail;
                fill = byte;
                continue;
            }
            2..=47 => {
                let (&low, tail) = input.split_last().ok_or("Missing extended packet")?;
                input = tail;
                let code = usize::from(u16::from_be_bytes([tag, low]));
                match tag {
                    2..=8 => ((code - 511) * 64, 0),
                    9..=15 => (0, (code - 2303) * 128),
                    _ => (code % 64, (code - 4096) / 64),
                }
            }
            _ => (usize::from(15 - (tag & 15)), usize::from(tag >> 4)),
        };
        if out.len() + literals + repeats > size {
            return Err(format!("RLE exceeds {size} bytes"));
        }
        let (bytes, tail) = input
            .split_at_checked(literals)
            .ok_or("Missing RLE literals")?;
        out.extend_from_slice(bytes);
        out.resize(out.len() + repeats, fill);
        input = tail;
    }
    if out.len() != size {
        return Err(format!("RLE produced {} of {size} bytes", out.len()));
    }
    Ok(out)
}
