pub struct FBase64;

impl FBase64 {
    /// Decode a standard alphabet payload and reject malformed padding or truncated groups.
    pub fn decode(text: &str) -> Result<Vec<u8>, String> {
        let data = text.trim_end_matches('=');
        let pad = text.len() - data.len();
        if pad > 2 || (pad != 0 && !text.len().is_multiple_of(4)) || data.len() % 4 == 1 {
            return Err("Invalid Base64 length or padding".into());
        }
        let mut bytes = Vec::with_capacity(data.len() / 4 * 3);
        let mut carry = 0u16;
        let mut bits = 0;
        for (i, b) in data.bytes().enumerate() {
            let digit = match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return Err(format!("Invalid Base64 digit at {i}")),
            };
            carry = (carry << 6) | u16::from(digit);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                bytes.push((carry >> bits) as u8);
                carry &= (1 << bits) - 1;
            }
        }
        if carry != 0 {
            return Err("Nonzero Base64 padding bits".into());
        }
        Ok(bytes)
    }
}
