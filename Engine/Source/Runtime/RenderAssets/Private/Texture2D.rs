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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FHalfFloatTextureData {
    pub width: usize,
    pub height: usize,
    pub texels: Vec<[u16; 4]>,
    pub srgb: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FHalfFloatCubeData {
    pub width: usize,
    pub faces: [Vec<[u16; 4]>; 6],
}

impl FHalfFloatCubeData {
    /// Downsample six linear HDR faces into a face-major mip chain for GPU cube textures.
    pub fn mip_chain(&self) -> Vec<Vec<u8>> {
        use ue_core::float16::FFloat16;
        let mut mips = Vec::with_capacity(6 * (self.width.ilog2() as usize + 1));
        for face in &self.faces {
            let mut side = self.width;
            let mut current: Vec<[f32; 4]> = face
                .iter()
                .map(|c| {
                    c.map(|h| {
                        let v = FFloat16(h).value();
                        if v.is_finite() { v.max(0.) } else { 0. }
                    })
                })
                .collect();
            loop {
                let mut bytes = Vec::with_capacity(current.len() * 8);
                for texel in &current {
                    for &ch in texel {
                        bytes.extend_from_slice(&FFloat16::encode(ch, false).0.to_le_bytes());
                    }
                }
                mips.push(bytes);
                if side <= 1 {
                    break;
                }
                let next_side = side / 2;
                let mut next = Vec::with_capacity(next_side * next_side);
                for y in 0..next_side {
                    for x in 0..next_side {
                        let mut sum = [0_f32; 4];
                        for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                            let px = current[(2 * y + dy) * side + (2 * x + dx)];
                            for c in 0..4 {
                                sum[c] += 0.25 * px[c];
                            }
                        }
                        next.push(sum);
                    }
                }
                current = next;
                side = next_side;
            }
        }
        mips
    }
}

struct FRawTextureSource {
    compression: String,
    format: String,
    width: usize,
    height: usize,
    compressed: Vec<u8>,
    srgb: bool,
    generate_mips: bool,
    swap_red_blue: bool,
    mip_count: usize,
    slice_valid: bool,
    long_lat: bool,
    max_texture_size: u32,
}

impl UTexture2D {
    /// Read the native texture source dimensions without decoding compressed pixel data.
    pub fn source_extent(bytes: &[u8]) -> Result<[usize; 2], String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Texture package: {e}"))?;
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing texture asset")?;
        let raw = Self::read_raw_source(bytes, &package, asset, false, false)?;
        Ok([raw.width, raw.height])
    }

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

    /// Decode uncompressed linear half-float texels for lookup tables and IES light profiles.
    pub fn half_float_source(bytes: &[u8]) -> Result<FHalfFloatTextureData, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Texture package failed: {e}"))?;
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing texture asset")?;
        let raw = Self::read_raw_source(bytes, &package, asset, false, true)?;
        if raw.compression != "TSCF_None" || raw.format != "TSF_RGBA16F" || !raw.slice_valid {
            return Err(format!(
                "Expected uncompressed TSF_RGBA16F source, got {} {}",
                raw.compression, raw.format
            ));
        }
        Self::validate_uncompressed(&raw, 8, false)?;
        let pixel_bytes = raw.width * raw.height * 8;
        let (chunks, _) = raw.compressed[..pixel_bytes].as_chunks::<8>();
        let texels = chunks
            .iter()
            .map(|c| {
                [
                    u16::from_le_bytes([c[0], c[1]]),
                    u16::from_le_bytes([c[2], c[3]]),
                    u16::from_le_bytes([c[4], c[5]]),
                    u16::from_le_bytes([c[6], c[7]]),
                ]
            })
            .collect();
        Ok(FHalfFloatTextureData {
            width: raw.width,
            height: raw.height,
            texels,
            srgb: raw.srgb,
        })
    }

    /// Decode six uncompressed square half-float cube faces preserving HDR radiance values.
    pub fn half_float_cube_source(bytes: &[u8]) -> Result<FHalfFloatCubeData, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Cube package failed: {e}"))?;
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing cube texture asset")?;
        if package.object(asset.class) != Ok("TextureCube") {
            return Err("Expected TextureCube asset".into());
        }
        let mut raw = Self::read_raw_source(bytes, &package, asset, true, false)?;
        if raw.long_lat {
            return Self::decode_longlat_cube(&mut raw);
        }
        if raw.compression != "TSCF_None" || raw.format != "TSF_RGBA16F" || !raw.slice_valid {
            return Err(format!(
                "Expected uncompressed TSF_RGBA16F cube, got {} {}",
                raw.compression, raw.format
            ));
        }
        Self::validate_uncompressed(&raw, 8, true)?;
        let side = raw.width;
        if side == 0 || !side.is_power_of_two() || raw.height != side * 6 {
            return Err(format!(
                "Unsupported cube extent {}x{}",
                raw.width, raw.height
            ));
        }
        let face_bytes = side * side * 8;
        let mut faces: [Vec<[u16; 4]>; 6] = std::array::from_fn(|_| Vec::new());
        for (i, dst) in faces.iter_mut().enumerate() {
            let start = i * face_bytes;
            let (chunks, _) = raw.compressed[start..start + face_bytes].as_chunks::<8>();
            *dst = chunks
                .iter()
                .map(|c| {
                    [
                        u16::from_le_bytes([c[0], c[1]]),
                        u16::from_le_bytes([c[2], c[3]]),
                        u16::from_le_bytes([c[4], c[5]]),
                        u16::from_le_bytes([c[6], c[7]]),
                    ]
                })
                .collect();
        }
        Ok(FHalfFloatCubeData { width: side, faces })
    }

    /// Match UE6 ComputeLongLatCubemapExtents power-of-two sizing clamped by MaxTextureSize.
    fn longlat_cube_extent(width: usize, max_texture_size: u32) -> usize {
        let out = 1u32 << ((width / 2).max(1) as u32).ilog2();
        let clamped = if out <= 32 || max_texture_size <= 32 {
            32
        } else if out > max_texture_size {
            1u32 << max_texture_size.ilog2()
        } else {
            out
        };
        clamped as usize
    }

    /// Convert uncompressed/UEDELTA single-slice LongLat image payload into linear RGB texels.
    fn decode_longlat_linear(raw: &mut FRawTextureSource) -> Result<Vec<[f32; 3]>, String> {
        use ue_core::float16::FFloat16;
        if !raw.slice_valid || (raw.compression != "TSCF_None" && raw.compression != "TSCF_UEDELTA")
        {
            return Err(format!(
                "Unsupported LongLat cube compression {}",
                raw.compression
            ));
        }
        let channels = match raw.format.as_str() {
            "TSF_BGRE8" | "TSF_BGRA8" => 4usize,
            "TSF_RGBA16F" => 8,
            "TSF_RGBA32F" => 16,
            other => return Err(format!("Unsupported LongLat cube format {other}")),
        };
        Self::validate_uncompressed(raw, channels, false)?;
        let pixel_bytes = raw.width * raw.height * channels;
        raw.compressed.truncate(pixel_bytes);
        if raw.compression == "TSCF_UEDELTA" {
            FImageCoreDelta::decode(&mut raw.compressed, raw.width, raw.height, channels)
                .map_err(|e| format!("Restore LongLat {}: {e}", raw.format))?;
        }
        let mut linear = Vec::with_capacity(raw.width * raw.height);
        match raw.format.as_str() {
            "TSF_BGRE8" => {
                for px in raw.compressed.as_chunks::<4>().0 {
                    if px[3] == 0 {
                        linear.push([0.; 3]);
                    } else {
                        let scale = 2.0_f32.powi(i32::from(px[3]) - 136);
                        linear.push([
                            (f32::from(px[2]) + 0.5) * scale,
                            (f32::from(px[1]) + 0.5) * scale,
                            (f32::from(px[0]) + 0.5) * scale,
                        ]);
                    }
                }
            }
            "TSF_BGRA8" => {
                let srgb_to_lin = |u: u8| {
                    let s = f32::from(u) / 255.0;
                    if !raw.srgb {
                        s
                    } else if s <= 0.04045 {
                        s / 12.92
                    } else {
                        ((s + 0.055) / 1.055).powf(2.4)
                    }
                };
                for px in raw.compressed.as_chunks::<4>().0 {
                    linear.push([srgb_to_lin(px[2]), srgb_to_lin(px[1]), srgb_to_lin(px[0])]);
                }
            }
            "TSF_RGBA16F" => {
                for px in raw.compressed.as_chunks::<8>().0 {
                    linear.push([
                        FFloat16(u16::from_le_bytes([px[0], px[1]])).value().max(0.),
                        FFloat16(u16::from_le_bytes([px[2], px[3]])).value().max(0.),
                        FFloat16(u16::from_le_bytes([px[4], px[5]])).value().max(0.),
                    ]);
                }
            }
            _ => {
                for px in raw.compressed.as_chunks::<16>().0 {
                    let r = f32::from_le_bytes([px[0], px[1], px[2], px[3]]).max(0.);
                    let g = f32::from_le_bytes([px[4], px[5], px[6], px[7]]).max(0.);
                    let b = f32::from_le_bytes([px[8], px[9], px[10], px[11]]).max(0.);
                    linear.push([r, g, b]);
                }
            }
        }
        Ok(linear)
    }

    /// Project a LongLat equirectangular source into six square HDR cube faces matching UE6.
    fn decode_longlat_cube(raw: &mut FRawTextureSource) -> Result<FHalfFloatCubeData, String> {
        use ue_core::float16::FFloat16;
        let w = raw.width;
        let h = raw.height;
        if w == 0 || h == 0 {
            return Err("Empty LongLat cube source".into());
        }
        let linear = Self::decode_longlat_linear(raw)?;
        let side = Self::longlat_cube_extent(w, raw.max_texture_size);
        let inv_side = 1.0 / side as f32;
        let inv_pi = std::f32::consts::FRAC_1_PI;
        let mut faces: [Vec<[u16; 4]>; 6] =
            std::array::from_fn(|_| Vec::with_capacity(side * side));
        let alpha = FFloat16::encode(1.0, false).0;
        for (face, dst) in faces.iter_mut().enumerate() {
            for y in 0..side {
                let sy = (y as f32 + 0.5) * inv_side * 2.0 - 1.0;
                for x in 0..side {
                    let sx = (x as f32 + 0.5) * inv_side * 2.0 - 1.0;
                    let inv_len = 1.0 / (sx * sx + sy * sy + 1.0).sqrt();
                    let (dx, dy, dz) = (sx * inv_len, sy * inv_len, inv_len);
                    let ret = match face {
                        0 => [dz, -dy, -dx],
                        1 => [-dz, -dy, dx],
                        2 => [dx, dz, dy],
                        3 => [dx, -dz, -dy],
                        4 => [dx, -dy, dz],
                        _ => [-dx, -dy, -dz],
                    };
                    let ws = [ret[0], ret[2], ret[1]];
                    let fx = ((1.0 + ws[0].atan2(-ws[2]) * inv_pi) * 0.5 * w as f32)
                        .clamp(0.0, (w - 1) as f32 + 0.9999);
                    let fy =
                        (ws[1].clamp(-1.0, 1.0).acos() * inv_pi * h as f32).clamp(0.0, h as f32);
                    let x0 = (fx as usize).min(w - 1);
                    let y0 = (fy as usize).min(h - 1);
                    let x1 = if x0 + 1 >= w { 0 } else { x0 + 1 };
                    let y1 = (y0 + 1).min(h - 1);
                    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
                    let c00 = linear[y0 * w + x0];
                    let c10 = linear[y0 * w + x1];
                    let c01 = linear[y1 * w + x0];
                    let c11 = linear[y1 * w + x1];
                    let mut out = [0u16; 4];
                    for ch in 0..3 {
                        let top = c00[ch] + (c10[ch] - c00[ch]) * tx;
                        let bot = c01[ch] + (c11[ch] - c01[ch]) * tx;
                        let val = top + (bot - top) * ty;
                        out[ch] = FFloat16::encode(
                            if val.is_finite() {
                                val.clamp(0.0, 65504.0)
                            } else {
                                0.0
                            },
                            false,
                        )
                        .0;
                    }
                    out[3] = alpha;
                    dst.push(out);
                }
            }
        }
        Ok(FHalfFloatCubeData { width: side, faces })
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

    /// Validate an uncompressed mip chain length before slicing the base level.
    fn validate_uncompressed(
        raw: &FRawTextureSource,
        channels: usize,
        cube: bool,
    ) -> Result<(), String> {
        let h = if cube { raw.height / 6 } else { raw.height };
        if raw.mip_count == 0 || raw.mip_count > raw.width.max(h).ilog2() as usize + 1 {
            return Err(format!("Invalid mip count {}", raw.mip_count));
        }
        let size = (0..raw.mip_count)
            .map(|i| (raw.width >> i).max(1) * (h >> i).max(1) * channels)
            .sum::<usize>();
        let expected = size * if cube { 6 } else { 1 };
        if raw.compressed.len() != expected {
            return Err(format!(
                "Invalid {} source length {}",
                raw.format,
                raw.compressed.len()
            ));
        }
        Ok(())
    }

    /// Read shared texture source metadata, dimensions and bulk payload.
    fn read_raw_source(
        bytes: &[u8],
        package: &FPackage,
        asset: &core_uobject::resource::FObjectExport,
        cube: bool,
        allow_light_profile: bool,
    ) -> Result<FRawTextureSource, String> {
        let class = package.object(asset.class);
        if !cube
            && class != Ok("Texture2D")
            && !(allow_light_profile && class == Ok("TextureLightProfile"))
        {
            return Err("Expected Texture2D asset".into());
        }
        let tags = FPropertyTag::read(bytes, package, asset)
            .map_err(|e| format!("Texture tags failed: {e}"))?;
        let source = tags
            .iter()
            .find(|p| p.name == "Source")
            .ok_or("Missing texture source metadata")?;
        let mut input = FArchive::new(source.data);
        let properties = FPropertyTag::fields(
            &mut input,
            &package.names,
            package.summary.property_version(),
        )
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
        let (width, height) = match (count("SizeX")?, count("SizeY")?) {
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
        let slices = count("NumSlices").map_err(|e| format!("Layout: {e}"))?;
        let layers = count("NumLayers").map_err(|e| format!("Layout: {e}"))?;
        let long_lat_prop = properties
            .iter()
            .any(|p| p.name == "bLongLatCubemap" && p.flags & 16 != 0);
        let long_lat = cube && (long_lat_prop || slices.unwrap_or(6) != 6);
        let height = if cube && !long_lat {
            if width != height || compression != "TSCF_None" || slices != Some(6) {
                return Err(format!(
                    "Expected six uncompressed square cube faces, got {width}x{height} {compression}"
                ));
            }
            6 * height
        } else {
            height
        };
        let slice_valid = if long_lat {
            slices.is_none_or(|n| n == 1) && layers.is_none_or(|n| n == 1)
        } else {
            slices.is_none_or(|n| n == if cube { 6 } else { 1 }) && layers.is_none_or(|n| n == 1)
        };
        let compressed = if package.summary.ue5 == 0 {
            Self::legacy_source(bytes, package, asset)
                .map_err(|e| format!("Legacy texture source: {e}"))?
        } else {
            FEditorBulkData::texture_payload(bytes, package, asset)
                .map_err(|e| format!("Texture source failed: {e}"))?
                .decompress(128 << 20)
                .map_err(|e| format!("Texture data failed: {e}"))?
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
        let max_texture_size = tags
            .iter()
            .find(|p| p.name == "MaxTextureSize")
            .and_then(|p| <[u8; 4]>::try_from(p.data).ok())
            .map(i32::from_le_bytes)
            .filter(|&v| v > 0)
            .map_or(u32::MAX, |v| v as u32);
        let mip_setting = tags
            .iter()
            .find(|p| p.name == "MipGenSettings")
            .map(|p| package.names.resolve(&mut FArchive::new(p.data)))
            .transpose()
            .map_err(|e| format!("Read texture MipGenSettings: {e}"))?;
        Ok(FRawTextureSource {
            swap_red_blue: compression == "TSCF_PNG" && format == "TSF_BGRA8",
            mip_count: count("NumMips")
                .map_err(|e| format!("Mip chain: {e}"))?
                .unwrap_or(1),
            compression,
            format,
            width,
            height,
            compressed,
            srgb,
            generate_mips: mip_setting.as_deref() != Some("TMGS_NoMipmaps"),
            slice_valid,
            long_lat,
            max_texture_size,
        })
    }

    /// Validate native texture source dimensions and bulk storage before decoding any pixels.
    fn read_source(
        bytes: &[u8],
        package: &FPackage,
        asset: &core_uobject::resource::FObjectExport,
        cube: bool,
    ) -> Result<FTextureSourceData, String> {
        let mut raw = Self::read_raw_source(bytes, package, asset, cube, false)?;
        let encoding = match raw.compression.as_str() {
            "TSCF_PNG" if raw.compressed.starts_with(b"\x89PNG\r\n\x1a\n") => {
                EThumbnailPayload::Png
            }
            "TSCF_JPEG" if raw.compressed.starts_with(&[0xff, 0xd8]) => EThumbnailPayload::Jpeg,
            "TSCF_UEDELTA" | "TSCF_None" => {
                if !raw.slice_valid {
                    return Err("Expected one texture source slice and layer".into());
                }
                let (encoding, channels) = match raw.format.as_str() {
                    "TSF_BGRA8" => (EThumbnailPayload::Bgra8, 4),
                    "TSF_RGBA16F" if raw.compression == "TSCF_None" => {
                        (EThumbnailPayload::Bgra8, 8)
                    }
                    "TSF_G8" => (EThumbnailPayload::Gray8, 1),
                    _ => {
                        return Err(format!(
                            "Unsupported {} format {}",
                            raw.compression, raw.format
                        ));
                    }
                };
                Self::validate_uncompressed(&raw, channels, cube)?;
                raw.compressed.truncate(raw.width * raw.height * channels);
                if raw.format == "TSF_RGBA16F" {
                    Self::convert_half_rgba(&mut raw.compressed);
                }
                if raw.compression == "TSCF_UEDELTA" {
                    FImageCoreDelta::decode(&mut raw.compressed, raw.width, raw.height, channels)
                        .map_err(|e| format!("Restore {}: {e}", raw.format))?;
                }
                encoding
            }
            _ => {
                return Err(format!(
                    "Invalid or unsupported texture payload {}",
                    raw.compression
                ));
            }
        };
        Ok(FTextureSourceData {
            image: FObjectThumbnail {
                width: raw.width,
                height: raw.height,
                encoding,
                swap_red_blue: raw.swap_red_blue,
                compressed: raw.compressed,
            },
            srgb: raw.srgb,
            cube,
            generate_mips: raw.generate_mips,
        })
    }
}
