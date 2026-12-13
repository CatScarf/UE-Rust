use core_uobject::{editor_bulk::FEditorBulkData, package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, thumbnail::FObjectThumbnail};

pub struct UTexture2D;

impl UTexture2D {
    /// Extract the original PNG source for a single editor texture, independently of its thumbnail.
    pub fn source_png(bytes: &[u8]) -> Result<FObjectThumbnail, String> {
        Self::source_with_gamma(bytes)
            .map(|(image, _)| image)
            .map_err(|e| format!("PNG extraction failed: {e}"))
    }

    /// Retain the texture sampling color space separately from thumbnail display settings.
    pub fn source_with_gamma(bytes: &[u8]) -> Result<(FObjectThumbnail, bool), String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Texture package failed: {e}"))?;
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing texture asset")?;
        if package
            .object(asset.class)
            .map_err(|e| format!("Texture class failed: {e}"))?
            != "Texture2D"
        {
            return Err("Expected Texture2D asset".into());
        }
        let tags = FPropertyTag::read(bytes, &package, asset)
            .map_err(|e| format!("Texture tags failed: {e}"))?;
        let source = tags
            .iter()
            .find(|p| p.name == "Source")
            .ok_or("Missing texture source metadata")?;
        let mut input = FArchive::new(source.data);
        let properties = FPropertyTag::fields(&mut input, &package.names, package.summary.ue5)
            .map_err(|e| format!("Texture source properties failed: {e}"))?;
        let setting = |key: &str| -> Result<String, String> {
            let tag = properties
                .iter()
                .find(|p| p.name == key)
                .ok_or_else(|| format!("Missing source {key}"))?;
            package
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("Source {key} failed: {e}"))
        };
        let compression =
            setting("CompressionFormat").map_err(|e| format!("Texture compression failed: {e}"))?;
        let format = setting("Format").map_err(|e| format!("Texture format failed: {e}"))?;
        let swap_red_blue = compression == "TSCF_PNG" && format == "TSF_BGRA8";
        let size = tags
            .iter()
            .find(|p| p.name == "ImportedSize")
            .ok_or("Texture has no imported dimensions")?;
        let mut ar = FArchive::new(size.data);
        let width = ar
            .count("width")
            .map_err(|e| format!("Texture width failed: {e}"))?;
        let height = ar
            .count("height")
            .map_err(|e| format!("Texture height failed: {e}"))?;
        if !(1..=2048).contains(&width) || !(1..=2048).contains(&height) {
            return Err(format!("Unsupported sprite dimensions {width}x{height}"));
        }
        let sources = FEditorBulkData::local_payloads(bytes, &package)
            .map_err(|e| format!("Texture source failed: {e}"))?;
        let [source] = sources.as_slice() else {
            return Err(format!(
                "Expected one texture source, got {}",
                sources.len()
            ));
        };
        let compressed = source
            .decompress(32 << 20)
            .map_err(|e| format!("Texture data failed: {e}"))?;
        if !compressed.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Texture source is not PNG".into());
        }
        let srgb = match tags.iter().find(|p| p.name == "SRGB") {
            None => true,
            Some(p)
                if p.types.first().is_some_and(|v| v == "BoolProperty") && p.data.is_empty() =>
            {
                p.flags & 16 != 0
            }
            Some(_) => return Err("Invalid texture SRGB flag".into()),
        };
        Ok((
            FObjectThumbnail {
                width,
                height,
                jpeg: false,
                swap_red_blue,
                compressed,
            },
            srgb,
        ))
    }
}
