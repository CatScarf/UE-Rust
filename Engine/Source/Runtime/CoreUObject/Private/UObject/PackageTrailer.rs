pub struct FPackageTrailer {
    pub offset: usize,
}

impl FPackageTrailer {
    /// Find a native package trailer from its fixed-size footer.
    pub fn read(bytes: &[u8]) -> Result<Option<Self>, String> {
        if !bytes.ends_with(&0x9e2a83c1u32.to_le_bytes()) {
            return Err("Missing end-of-package marker".into());
        }
        let Some(footer) = bytes.last_chunk::<20>() else {
            return Err("Incomplete footer".into());
        };
        if !footer.starts_with(&0x29bfca045138de76u64.to_le_bytes()) {
            return Ok(None);
        }
        let raw = footer[8..16]
            .try_into()
            .map_err(|e| format!("Trailer length failed: {e}"))?;
        let length = usize::try_from(u64::from_le_bytes(raw))
            .map_err(|e| format!("Trailer too large: {e}"))?;
        let offset = bytes
            .len()
            .checked_sub(length)
            .ok_or("Trailer exceeds file size")?;
        if length < 48 || !bytes[offset..].starts_with(&0xd1c43b2e80a5f697u64.to_le_bytes()) {
            return Err("Invalid package trailer header".into());
        }
        Ok(Some(Self { offset }))
    }
}
