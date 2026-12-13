use super::{package::FPackage, trailer::FPackageTrailer};
use std::{fs, io::Write, path::Path};

pub struct FSavePackage;

impl FSavePackage {
    const PRIVATE: u32 = 0x800;

    /// Hash header and exports with the native 20-byte saved hash field zeroed.
    fn hash(bytes: &[u8], end: usize) -> Result<[u8; 20], String> {
        if end < 44 || end > bytes.len() {
            return Err("Invalid package hash range".into());
        }
        let mut hasher = blake3::Hasher::new();
        hasher.update(&bytes[..24]);
        hasher.update(&[0; 20]);
        hasher.update(&bytes[44..end]);
        hasher.finalize().as_bytes()[..20]
            .try_into()
            .map_err(|e| format!("BLAKE3-160 encoding failed: {e}"))
    }

    /// Validate a self-contained versioned editor package before a fixed-width edit.
    fn validated(bytes: &[u8]) -> Result<(FPackage, usize), String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Package tables failed: {e}"))?;
        if package.summary.ue5 < 1016 || package.summary.flags & 0x200 != 0 {
            return Err("Editing requires an uncooked package with a saved hash".into());
        }
        let trailer =
            FPackageTrailer::read(bytes).map_err(|e| format!("Trailer validation failed: {e}"))?;
        let end = trailer.map_or(bytes.len(), |t| t.offset);
        if end < package.summary.header
            || package.exports.iter().any(|e| {
                e.size > 0
                    && (e.offset < package.summary.header as u64
                        || e.offset.checked_add(e.size).is_none_or(|n| n > end as u64))
            })
        {
            return Err("Invalid or external export payload".into());
        }
        let digest = Self::hash(bytes, end).map_err(|e| format!("Package hash failed: {e}"))?;
        if bytes[24..44] != digest {
            return Err("Package saved hash mismatch".into());
        }
        Ok((package, end))
    }

    /// Change cross-mount accessibility without moving or decoding opaque export payloads.
    pub fn set_private(bytes: &mut [u8], private: bool) -> Result<(), String> {
        let (package, end) =
            Self::validated(bytes).map_err(|e| format!("Source verification failed: {e}"))?;
        let old = package.summary.flags;
        let flags = if private {
            old | Self::PRIVATE
        } else {
            old & !Self::PRIVATE
        };
        let pos = package.summary.flags_offset;
        bytes[pos..pos + 4].copy_from_slice(&flags.to_le_bytes());
        let digest =
            Self::hash(bytes, end).map_err(|e| format!("Failed to update native hash: {e}"))?;
        bytes[24..44].copy_from_slice(&digest);
        Ok(())
    }

    /// Save a checked copy without modifying the original or replacing existing files.
    pub fn save_as(source: &Path, output: &Path, private: bool) -> Result<(), String> {
        if source.file_name() != output.file_name()
            || !matches!(
                source.extension().and_then(|x| x.to_str()),
                Some("uasset" | "umap")
            )
        {
            return Err("Keep the native package filename in a separate output directory".into());
        }
        for ext in ["ubulk", "uexp", "uptnl"] {
            for p in [source, output] {
                if p.with_extension(ext)
                    .try_exists()
                    .map_err(|e| format!("Failed to check .{ext}: {e}"))?
                {
                    return Err(format!("Split package .{ext} writes are not supported"));
                }
            }
        }
        let mut bytes =
            fs::read(source).map_err(|e| format!("Failed to read {}: {e}", source.display()))?;
        Self::set_private(&mut bytes, private)
            .map_err(|e| format!("Native package edit failed: {e}"))?;
        let mut file = fs::File::create_new(output)
            .map_err(|e| format!("Failed to create {}: {e}", output.display()))?;
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| format!("Failed to save package: {e}"))?;
        drop(file);
        let saved = fs::read(output).map_err(|e| format!("Failed to reopen package: {e}"))?;
        let (parsed, _) =
            Self::validated(&saved).map_err(|e| format!("Output verification failed: {e}"))?;
        if bytes != saved || (parsed.summary.flags & Self::PRIVATE != 0) != private {
            return Err("Saved package differs from intended edit".into());
        }
        Ok(())
    }
}
