use super::FTextLocalizationManager;

#[derive(Clone, Copy, Debug)]
pub struct FText<'a> {
    pub namespace: &'a str,
    pub key: &'a str,
    pub source: &'a str,
}

impl<'a> FText<'a> {
    /// Hash UTF-16 code units with the four-byte character width of FCrc::StrCrc32.
    pub fn source_hash(source: &str) -> u32 {
        let mut crc = u32::MAX;
        for ch in source.encode_utf16().take_while(|&ch| ch != 0) {
            crc ^= u32::from(ch);
            for _ in 0..32 {
                crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
            }
        }
        !crc
    }

    /// Resolve a stable text identity without translating dynamic user data.
    pub fn localized(namespace: &'a str, key: &'a str, source: &'a str) -> &'a str {
        let text = Self {
            namespace,
            key,
            source,
        };
        FTextLocalizationManager::current().map_or(source, |manager| manager.display(text))
    }
}
