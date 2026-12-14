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

    /// Look up a command by identity when the host supplies the localized text and no source hash.
    pub fn by_key(namespace: &str, key: &str, fallback: &'a str) -> &'a str {
        FTextLocalizationManager::current()
            .and_then(|manager| {
                manager
                    .resources
                    .iter()
                    .find_map(|resource| resource.namespaces.get(namespace)?.get(key))
            })
            .map_or(fallback, |entry| &entry.translation)
    }

    /// Resolve a reflected field or class without translating instance labels.
    pub fn display_name(key: &'a str, fallback: &'a str) -> &'a str {
        Self::by_key("UObjectDisplayNames", key, fallback)
    }

    /// Strip the script package from a native actor type before looking up its display name.
    pub fn class_name(path: &'a str) -> &'a str {
        let name = path.rsplit('.').next().unwrap_or(path);
        Self::display_name(name, name)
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
