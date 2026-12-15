use core_uobject::{editor_bulk::FEditorBulkData, package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, thumbnail::FObjectThumbnail};

use image_core::FImageCoreDelta;
use ue_core::thumbnail::EThumbnailPayload;

pub struct UTexture2D;

pub struct FTextureSourceData {
    pub image: FObjectThumbnail,
    pub srgb: bool,
    pub cube: bool,
    pub generate_mips: bool,
}

impl UTexture2D {
    /// Load a source image without substituting the package browser thumbnail.
    pub fn source(bytes: &[u8]) -> Result<FObjectThumbnail, String> {
        Self::source_with_gamma(bytes)
            .map(|(image, _)| image)
            .map_err(|e| format!("Source image: {e}"))
    }

    /// Require original PNG storage for callers that need the encoded file.
    pub fn source_png(bytes: &[u8]) -> Result<FObjectThumbnail, String> {
        let source = Self::source(bytes).map_err(|e| format!("PNG extraction failed: {e}"))?;
        if source.encoding != EThumbnailPayload::Png {
            return Err("Texture source is not PNG".into());
        }
        Ok(source)
    }

    /// Read the original texture source behind legacy UObject and strip metadata.
    fn legacy_source(
        bytes: &[u8],
        package: &FPackage,
        asset: &core_uobject::resource::FObjectExport,
    ) -> Result<Vec<u8>, String> {
        let end = asset
            .offset
            .checked_add(asset.size)
            .ok_or("Texture export overflow")?;
        let data = bytes
            .get(asset.offset as usize..end as usize)
            .ok_or("Missing texture export bytes")?;
        let mut ar = FArchive::new(data);
        FPropertyTag::fields(&mut ar, &package.names, package.summary.ue4)
            .map_err(|e| format!("Texture fields: {e}"))?;
        if ar
            .boolean()
            .map_err(|e| format!("Texture GUID flag: {e}"))?
        {
            ar.guid().map_err(|e| format!("Texture GUID: {e}"))?;
        }
        if ar.take(2).map_err(|e| format!("Source strip flags: {e}"))?[0] & 1 != 0 {
            return Err("Texture source stripped from package".into());
        }
        core_uobject::bulk::FByteBulkData::read(
            &mut ar,
            bytes,
            package.summary.bulk_data_start,
            128 << 20,
        )
        .map(std::borrow::Cow::into_owned)
        .map_err(|e| format!("Texture source bytes: {e}"))
    }

    /// Convert linear half-float source channels to the normalized material upload format.
    fn convert_half_rgba(bytes: &mut Vec<u8>) {
        let count = bytes.len() / 8;
        for pixel in 0..count {
            let channel = |c: usize| {
                let offset = 8 * pixel + 2 * c;
                let bits = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
                match bits {
                    0..=0x03ff | 0x7c01..=0xffff => 0,
                    0x3c00..=0x7c00 => 255,
                    _ => {
                        let value = f32::from_bits((u32::from(bits) << 13) + (112 << 23));
                        (value * 255.).round() as u8
                    }
                }
            };
            let bgra = [channel(2), channel(1), channel(0), channel(3)];
            bytes[4 * pixel..4 * pixel + 4].copy_from_slice(&bgra);
        }
        bytes.truncate(count * 4);
    }

    /// Retain the texture sampling color space separately from thumbnail display settings.
    pub fn source_with_gamma(bytes: &[u8]) -> Result<(FObjectThumbnail, bool), String> {
        Self::material_source(bytes, false)
            .map(|(image, gamma, _)| (image, gamma))
            .map_err(|e| format!("Texture export: {e}"))
    }

    /// Decode layered cube sources only for material paths with a typed cube sampler.
    pub fn material_source(
        bytes: &[u8],
        allow_cube: bool,
    ) -> Result<(FObjectThumbnail, bool, bool), String> {
        Self::build_source(bytes, allow_cube)
            .map(|data| (data.image, data.srgb, data.cube))
            .map_err(|e| format!("Read material texture settings: {e}"))
    }

    /// Carry the serialized mip policy through decoding, including single-level UI textures.
    pub fn build_source(bytes: &[u8], allow_cube: bool) -> Result<FTextureSourceData, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Texture package failed: {e}"))?;
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing texture asset")?;
        let cube = allow_cube && package.object(asset.class) == Ok("TextureCube");
        Self::read_source(bytes, &package, asset, cube).map_err(|e| format!("Material image: {e}"))
    }

    /// Decode a texture subobject such as a font page in its owning package.
    pub fn export_source(
        bytes: &[u8],
        package: &FPackage,
        asset: &core_uobject::resource::FObjectExport,
    ) -> Result<(FObjectThumbnail, bool), String> {
        Self::read_source(bytes, package, asset, false)
            .map(|data| (data.image, data.srgb))
            .map_err(|e| format!("Texture page: {e}"))
    }

    /// Decode a nested texture and its build flags using the owner's name map.
    pub fn page_source(
        bytes: &[u8],
        package: &FPackage,
        asset: &core_uobject::resource::FObjectExport,
    ) -> Result<FTextureSourceData, String> {
        Self::read_source(bytes, package, asset, false)
            .map_err(|e| format!("Page build settings: {e}"))
    }

    /// Validate native texture source dimensions and bulk storage before decoding any pixels.
    fn read_source(
        bytes: &[u8],
        package: &FPackage,
        asset: &core_uobject::resource::FObjectExport,
        cube: bool,
    ) -> Result<FTextureSourceData, String> {
        if !cube && package.object(asset.class) != Ok("Texture2D") {
            return Err("Expected Texture2D asset".into());
        }
        let tags = FPropertyTag::read(bytes, package, asset)
            .map_err(|e| format!("Texture tags failed: {e}"))?;
        let source = tags
            .iter()
            .find(|p| p.name == "Source")
            .ok_or("Missing texture source metadata")?;
        let mut input = FArchive::new(source.data);
        let version = package.summary.property_version();
        let properties = FPropertyTag::fields(&mut input, &package.names, version)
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
        let compression = if properties.iter().any(|p| p.name == "CompressionFormat") {
            setting("CompressionFormat").map_err(|e| format!("Texture compression failed: {e}"))?
        } else if properties
            .iter()
            .any(|p| p.name == "bPNGCompressed" && p.flags & 16 != 0)
        {
            String::from("TSCF_PNG")
        } else {
            String::from("TSCF_None")
        };
        let format = setting("Format").map_err(|e| format!("Texture format failed: {e}"))?;
        let swap_red_blue = compression == "TSCF_PNG" && format == "TSF_BGRA8";
        let count = |key: &str| -> Result<Option<usize>, String> {
            properties
                .iter()
                .find(|p| p.name == key)
                .map(|field| {
                    FArchive::new(field.data)
                        .count(key)
                        .map_err(|e| format!("Source {key}: {e}"))
                })
                .transpose()
        };
        let width = count("SizeX").map_err(|e| format!("Width: {e}"))?;
        let height = count("SizeY").map_err(|e| format!("Height: {e}"))?;
        let (width, height) = match (width, height) {
            (Some(w), Some(h)) => (w, h),
            (None, None) => {
                let size = tags
                    .iter()
                    .find(|p| p.name == "ImportedSize")
                    .ok_or("Missing source dimensions")?;
                let mut ar = FArchive::new(size.data);
                (
                    ar.count("width")
                        .map_err(|e| format!("Imported width: {e}"))?,
                    ar.count("height")
                        .map_err(|e| format!("Imported height: {e}"))?,
                )
            }
            _ => return Err("Incomplete texture source dimensions".into()),
        };
        if !FObjectThumbnail::supports_extent(width, height) {
            return Err(format!("Unsupported texture dimensions {width}x{height}"));
        }
        let height = if cube {
            if width != height
                || compression != "TSCF_None"
                || count("NumSlices").map_err(|e| format!("Cube slices: {e}"))? != Some(6)
            {
                return Err(format!(
                    "Expected six uncompressed square cube faces, got {width}x{height} {compression}"
                ));
            }
            6 * height
        } else {
            height
        };
        let mut compressed = if package.summary.ue5 == 0 {
            Self::legacy_source(bytes, package, asset)
                .map_err(|e| format!("Legacy texture source: {e}"))?
        } else {
            FEditorBulkData::texture_payload(bytes, package, asset)
                .map_err(|e| format!("Texture source failed: {e}"))?
                .decompress(128 << 20)
                .map_err(|e| format!("Texture data failed: {e}"))?
        };
        let encoding = match compression.as_str() {
            "TSCF_PNG" if compressed.starts_with(b"\x89PNG\r\n\x1a\n") => EThumbnailPayload::Png,
            "TSCF_JPEG" if compressed.starts_with(&[0xff, 0xd8]) => EThumbnailPayload::Jpeg,
            "TSCF_UEDELTA" | "TSCF_None" => {
                for key in ["NumSlices", "NumLayers"] {
                    if count(key)
                        .map_err(|e| format!("Layout: {e}"))?
                        .is_some_and(|n| n != if cube && key == "NumSlices" { 6 } else { 1 })
                    {
                        return Err(format!("Expected one texture source {key}"));
                    }
                }
                let (encoding, channels) = match format.as_str() {
                    "TSF_BGRA8" => (EThumbnailPayload::Bgra8, 4),
                    "TSF_RGBA16F" if compression == "TSCF_None" => (EThumbnailPayload::Bgra8, 8),
                    "TSF_G8" => (EThumbnailPayload::Gray8, 1),
                    _ => return Err(format!("Unsupported {compression} format {format}")),
                };
                let mips = count("NumMips")
                    .map_err(|e| format!("Mip chain: {e}"))?
                    .unwrap_or(1);
                let h = if cube { height / 6 } else { height };
                if mips == 0 || mips > width.max(h).ilog2() as usize + 1 {
                    return Err(format!("Invalid mip count {mips}"));
                }
                let size = (0..mips)
                    .map(|i| (width >> i).max(1) * (h >> i).max(1) * channels)
                    .sum::<usize>();
                let expected = size * if cube { 6 } else { 1 };
                if compressed.len() != expected {
                    return Err(format!(
                        "Invalid {format} source length {}",
                        compressed.len()
                    ));
                }
                compressed.truncate(width * height * channels);
                if format == "TSF_RGBA16F" {
                    Self::convert_half_rgba(&mut compressed);
                }
                if compression == "TSCF_UEDELTA" {
                    FImageCoreDelta::decode(&mut compressed, width, height, channels)
                        .map_err(|e| format!("Restore {format}: {e}"))?;
                }
                encoding
            }
            _ => {
                return Err(format!(
                    "Invalid or unsupported texture payload {compression}"
                ));
            }
        };
        let srgb = match tags.iter().find(|p| p.name == "SRGB") {
            None => true,
            Some(p)
                if p.types.first().is_some_and(|v| v == "BoolProperty") && p.data.is_empty() =>
            {
                p.flags & 16 != 0
            }
            Some(_) => return Err("Invalid texture SRGB flag".into()),
        };
        let setting = tags
            .iter()
            .find(|p| p.name == "MipGenSettings")
            .map(|p| package.names.resolve(&mut FArchive::new(p.data)))
            .transpose()
            .map_err(|e| format!("Read texture MipGenSettings: {e}"))?;
        Ok(FTextureSourceData {
            image: FObjectThumbnail {
                width,
                height,
                encoding,
                swap_red_blue,
                compressed,
            },
            srgb,
            cube,
            generate_mips: setting.as_deref() != Some("TMGS_NoMipmaps"),
        })
    }
}
