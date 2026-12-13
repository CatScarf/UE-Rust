use crate::archive::FArchive;
use std::{collections::HashMap, sync::Arc};

pub struct Entry {
    pub source_hash: u32,
    pub translation: Arc<str>,
}

#[derive(Default)]
pub struct FTextLocalizationResource {
    pub namespaces: HashMap<String, HashMap<String, Entry>>,
    pub entries: usize,
}

impl FTextLocalizationResource {
    /// Parse optimized localization keys, preserving their namespace and source identity.
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let mut ar = FArchive::new(data);
        let magic = ar
            .guid()
            .map_err(|e| format!("Localization magic failed: {e}"))?;
        if magic != [0x7574140e, 0xfc034a67, 0x9d90154a, 0x1b7f37c3] {
            return Err("Invalid localization resource signature".into());
        }
        let version = ar
            .take(1)
            .map_err(|e| format!("Localization version failed: {e}"))?[0];
        if !matches!(version, 2 | 3) {
            return Err(format!(
                "Unsupported localization resource version {version}"
            ));
        }
        let raw = ar
            .take(8)
            .map_err(|e| format!("String table offset failed: {e}"))?;
        let offset = i64::from_le_bytes(
            raw.try_into()
                .map_err(|e| format!("Bad table offset: {e}"))?,
        );
        let offset =
            usize::try_from(offset).map_err(|e| format!("Invalid string table location: {e}"))?;
        let (keys, strings) = data
            .split_at_checked(offset)
            .ok_or("String table outside resource")?;
        let pool =
            Self::strings(strings).map_err(|e| format!("Localized string table failed: {e}"))?;
        let mut keys = FArchive::new(
            keys.get(ar.position..)
                .ok_or("String table overlaps localization header")?,
        );
        let total = keys
            .count("entries")
            .map_err(|e| format!("Missing entry count: {e}"))?;
        let spaces = keys
            .count("namespaces")
            .map_err(|e| format!("Missing namespace count: {e}"))?;
        let mut result = Self::default();
        for i in 0..spaces {
            let ns = Self::key(&mut keys).map_err(|e| format!("Namespace {i} failed: {e}"))?;
            let count = keys
                .count("keys")
                .map_err(|e| format!("Namespace {ns} count failed: {e}"))?;
            if count > total - result.entries {
                return Err(format!("Namespace {ns} exceeds declared entries"));
            }
            let bucket = result.namespaces.entry(ns).or_default();
            for j in 0..count {
                let key = Self::key(&mut keys).map_err(|e| format!("Key {i}/{j} failed: {e}"))?;
                let source_hash = keys
                    .i32("source hash")
                    .map_err(|e| format!("Key {key} hash failed: {e}"))?
                    as u32;
                let index = keys
                    .count("pool index")
                    .map_err(|e| format!("Key {key} index failed: {e}"))?;
                let translation = pool
                    .get(index)
                    .ok_or_else(|| format!("Key {key} has invalid string index {index}"))?
                    .clone();
                if bucket
                    .insert(
                        key,
                        Entry {
                            source_hash,
                            translation,
                        },
                    )
                    .is_some()
                {
                    return Err(format!("Duplicate localization key at {i}/{j}"));
                }
            }
            result.entries += count;
        }
        if keys.position + ar.position != offset || total != result.entries {
            return Err("Localization table size mismatch".into());
        }
        Ok(result)
    }

    /// Discard the serialized lookup accelerator and keep the full comparison string.
    fn key(ar: &mut FArchive<'_>) -> Result<String, String> {
        ar.take(4)
            .map_err(|e| format!("Text key hash failed: {e}"))?;
        ar.string()
            .map_err(|e| format!("Text key string failed: {e}"))
    }

    /// Read the shared translation pool once even when many keys use the same text.
    fn strings(bytes: &[u8]) -> Result<Vec<Arc<str>>, String> {
        let mut ar = FArchive::new(bytes);
        let count = ar
            .count("strings")
            .map_err(|e| format!("Missing pool size: {e}"))?;
        if count > bytes.len() / 8 {
            return Err("String pool count exceeds input".into());
        }
        let mut strings = Vec::with_capacity(count);
        for i in 0..count {
            let value = ar.string().map_err(|e| format!("String {i} failed: {e}"))?;
            let refs = ar
                .i32("references")
                .map_err(|e| format!("Reference count {i} failed: {e}"))?;
            if refs < -1 {
                return Err(format!("Invalid reference count {refs}"));
            }
            strings.push(Arc::from(value));
        }
        if ar.position != bytes.len() {
            return Err("Trailing bytes in string pool".into());
        }
        Ok(strings)
    }
}
