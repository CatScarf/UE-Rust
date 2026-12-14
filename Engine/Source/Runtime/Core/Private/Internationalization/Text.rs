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

use crate::archive::FArchive;
use std::collections::BTreeMap;

impl FText<'_> {
    /// Resolve a serialized text property against the active localization resources.
    pub fn deserialize(data: &[u8]) -> Result<String, String> {
        Self::deserialize_with_notes(data, false).map_err(|e| format!("Deserialize text: {e}"))
    }

    /// Consume optional editor-only notes in every nested base history.
    pub fn deserialize_with_notes(data: &[u8], notes: bool) -> Result<String, String> {
        let mut input = FArchive::new(data);
        let value =
            Self::history(&mut input, 0, notes).map_err(|e| format!("Text history: {e}"))?;
        if input.position != data.len() {
            return Err(format!(
                "Unexpected {} bytes after text",
                data.len() - input.position
            ));
        }
        Ok(value)
    }

    /// Bound recursive format patterns and nested text arguments.
    fn history(ar: &mut FArchive<'_>, depth: usize, notes: bool) -> Result<String, String> {
        if depth >= 32 {
            return Err("Text nesting exceeds 32 levels".into());
        }
        ar.i32("text flags")
            .map_err(|e| format!("Read flags: {e}"))?;
        let kind = ar.take(1).map_err(|e| format!("History kind: {e}"))?[0];
        match kind {
            255 => {
                if ar.boolean().map_err(|e| format!("Invariant flag: {e}"))? {
                    ar.string().map_err(|e| format!("Invariant string: {e}"))
                } else {
                    Ok(String::new())
                }
            }
            0 => {
                let namespace = ar.string().map_err(|e| format!("Namespace: {e}"))?;
                let key = ar.string().map_err(|e| format!("Localization key: {e}"))?;
                let source = ar.string().map_err(|e| format!("Source: {e}"))?;
                if notes {
                    ar.string().map_err(|e| format!("Developer notes: {e}"))?;
                }
                Ok(FText::localized(&namespace, &key, &source).to_owned())
            }
            4 | 5 => super::decimal::FNumberFormattingOptions::history(ar, kind == 5)
                .map_err(|e| format!("Number history: {e}")),
            10 => {
                let source =
                    Self::history(ar, depth + 1, notes).map_err(|e| format!("Case source: {e}"))?;
                match ar.take(1).map_err(|e| format!("Transform kind: {e}"))?[0] {
                    0 => Ok(source.to_lowercase()),
                    1 => Ok(source.to_uppercase()),
                    other => Err(format!("Unknown text transform {other}")),
                }
            }
            1..=3 => {
                let pattern = Self::history(ar, depth + 1, notes)
                    .map_err(|e| format!("Format pattern: {e}"))?;
                let count = ar
                    .count("arguments")
                    .map_err(|e| format!("Format count: {e}"))?;
                let mut args = BTreeMap::new();
                for index in 0..count {
                    let name = if kind == 2 {
                        index.to_string()
                    } else {
                        ar.string().map_err(|e| format!("Argument {index}: {e}"))?
                    };
                    let ty = ar.take(1).map_err(|e| format!("Argument {name}: {e}"))?[0];
                    let value = match ty {
                        0 if kind != 3 => i64::from_le_bytes(
                            Self::numeric(ar).map_err(|e| format!("Integer {name}: {e}"))?,
                        )
                        .to_string(),
                        1 if kind != 3 => u64::from_le_bytes(
                            Self::numeric(ar).map_err(|e| format!("Unsigned {name}: {e}"))?,
                        )
                        .to_string(),
                        2 => f32::from_le_bytes(
                            Self::numeric(ar).map_err(|e| format!("Float {name}: {e}"))?,
                        )
                        .to_string(),
                        3 => f64::from_le_bytes(
                            Self::numeric(ar).map_err(|e| format!("Double {name}: {e}"))?,
                        )
                        .to_string(),
                        4 => Self::history(ar, depth + 1, notes)
                            .map_err(|e| format!("Text argument {name}: {e}"))?,
                        _ => return Err(format!("Unsupported format argument {name} type {ty}")),
                    };
                    args.insert(name, value);
                }
                Self::substitute(&pattern, &args).map_err(|e| format!("Format text: {e}"))
            }
            _ => Err(format!("Unsupported text history {kind}")),
        }
    }

    /// Read a fixed-width numeric argument from an unaligned text stream.
    fn numeric<const N: usize>(ar: &mut FArchive<'_>) -> Result<[u8; N], String> {
        ar.take(N)
            .map_err(|e| format!("Numeric value: {e}"))?
            .try_into()
            .map_err(|e| format!("Numeric width: {e}"))
    }

    /// Replace named fields in one pass without interpreting braces in inserted text.
    fn substitute(mut pattern: &str, args: &BTreeMap<String, String>) -> Result<String, String> {
        let mut out = String::new();
        while let Some((prefix, rest)) = pattern.split_once('{') {
            out.push_str(prefix);
            let Some((key, tail)) = rest.split_once('}') else {
                out.push('{');
                pattern = rest;
                break;
            };
            if let Some(value) = args.get(key) {
                if out.len().saturating_add(value.len()) > 1 << 20 {
                    return Err("Expanded text exceeds 1 MiB".into());
                }
                out.push_str(value);
            } else {
                out.push('{');
                out.push_str(key);
                out.push('}');
            }
            pattern = tail;
        }
        out.push_str(pattern);
        Ok(out)
    }
}
