use core_uobject::{editor_bulk::FEditorBulkData, package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, thumbnail::FObjectThumbnail};

pub struct UTexture2D;

impl UTexture2D {
    /// Extract the original PNG source for a single editor texture, independently of its thumbnail.
    pub fn source_png(bytes: &[u8]) -> Result<FObjectThumbnail, String> {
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
        Ok(FObjectThumbnail {
            width,
            height,
            jpeg: false,
            compressed,
        })
    }
}
