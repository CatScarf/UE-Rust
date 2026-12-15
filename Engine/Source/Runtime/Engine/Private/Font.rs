use crate::material_compiler::FMaterialTextureData;
use crate::materials::texture::UTexture2D;
use core_uobject::{package::FPackage, property::FPropertyTag};
use std::sync::Arc;
use ue_core::archive::FArchive;

pub struct FFontCharacter {
    pub start: [usize; 2],
    pub size: [usize; 2],
    pub page: usize,
    pub vertical_offset: i32,
}

pub struct FFontPage {
    pub extent: [usize; 2],
    pub(crate) source: Arc<FMaterialTextureData>,
}

pub struct UFont {
    pub characters: Vec<FFontCharacter>,
    pub pages: Vec<FFontPage>,
    pub kerning: i32,
    pub max_height: usize,
}

impl UFont {
    /// Read offline font metrics and resolve embedded atlas exports.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Font package: {e}"))?;
        let font = package
            .exports
            .iter()
            .find(|item| item.asset && package.object(item.class) == Ok("Font"))
            .ok_or("Missing Font asset")?;
        let tags = FPropertyTag::read(bytes, &package, font)
            .map_err(|e| format!("Font properties: {e}"))?;
        let find = |key: &str| {
            tags.iter()
                .find(|t| t.name == key)
                .ok_or_else(|| format!("Missing Font.{key}"))
        };
        if tags
            .iter()
            .any(|t| t.name == "IsRemapped" && t.flags & 16 != 0)
        {
            return Err("Remapped offline fonts require a character map".into());
        }
        let characters = Self::characters(
            &package,
            find("Characters").map_err(|e| format!("Glyphs: {e}"))?,
        )
        .map_err(|e| format!("Font characters: {e}"))?;
        let max_height = characters
            .iter()
            .map(|c| c.size[1])
            .max()
            .ok_or("Empty character array")?
            .max(1);
        let kerning = tags
            .iter()
            .find(|t| t.name == "Kerning")
            .map(|t| FArchive::new(t.data).i32("Kerning"))
            .transpose()
            .map_err(|e| format!("Font kerning: {e}"))?
            .unwrap_or(0);
        let mut input = FArchive::new(find("Textures").map_err(|e| format!("Atlas: {e}"))?.data);
        let count = input
            .count("font pages")
            .map_err(|e| format!("Page count: {e}"))?;
        let mut pages = Vec::new();
        let hash = blake3::hash(bytes);
        for index in 0..count {
            let id = input
                .i32("page export")
                .map_err(|e| format!("Page {index}: {e}"))?;
            let item = crate::level::ULevel::export(&package, id)
                .map_err(|e| format!("Page {index} export: {e}"))?;
            let page = FFontPage::read(bytes, &package, item, hash, id)
                .map_err(|e| format!("Font page {index}: {e}"))?;
            pages.push(page);
        }
        for glyph in &characters {
            if glyph.size.contains(&0) {
                continue;
            }
            let page = pages.get(glyph.page).ok_or("Missing glyph page")?;
            if (0..2).any(|i| glyph.start[i].saturating_add(glyph.size[i]) > page.extent[i]) {
                return Err(format!("Glyph outside page {}", glyph.page));
            }
        }
        Ok(Self {
            characters,
            pages,
            kerning,
            max_height,
        })
    }

    /// Decode the packed native FontCharacter serializer without alignment padding.
    fn characters(
        package: &FPackage,
        tag: &FPropertyTag<'_>,
    ) -> Result<Vec<FFontCharacter>, String> {
        let mut ar = FArchive::new(tag.data);
        let n = ar
            .count("characters")
            .map_err(|e| format!("Character count: {e}"))?;
        let version = package.summary.property_version();
        if (500..1012).contains(&version) {
            let (inner, _) = FPropertyTag::legacy(&mut ar, &package.names, version)
                .map_err(|e| format!("Character array header: {e}"))?
                .ok_or("Missing character type")?;
            if inner.types.get(1).map(String::as_str) != Some("FontCharacter") {
                return Err("Not a legacy FontCharacter array".into());
            }
        } else if version >= 1012 && tag.types.get(2).map(String::as_str) != Some("FontCharacter") {
            return Err("Not a FontCharacter array".into());
        }
        if n.checked_mul(21) != Some(tag.data.len() - ar.position) {
            return Err(format!("Invalid glyph stream for {n} entries"));
        }
        let mut result = Vec::with_capacity(n);
        for i in 0..n {
            let start = [
                ar.count("StartU")
                    .map_err(|e| format!("Glyph {i} U: {e}"))?,
                ar.count("StartV")
                    .map_err(|e| format!("Glyph {i} V: {e}"))?,
            ];
            let size = [
                ar.count("USize")
                    .map_err(|e| format!("Glyph {i} width: {e}"))?,
                ar.count("VSize")
                    .map_err(|e| format!("Glyph {i} height: {e}"))?,
            ];
            let page = ar.take(1).map_err(|e| format!("Glyph {i} page: {e}"))?[0] as usize;
            let vertical_offset = ar
                .i32("VerticalOffset")
                .map_err(|e| format!("Glyph {i} offset: {e}"))?;
            result.push(FFontCharacter {
                start,
                size,
                page,
                vertical_offset,
            });
        }
        Ok(result)
    }

    /// Use the offline font's missing-character cell for unsupported printable values.
    pub fn glyph(&self, code: u16) -> Option<&FFontCharacter> {
        self.characters
            .get(code as usize)
            .filter(|g| g.size[1] != 0 || code < 32)
            .or_else(|| self.characters.get(127))
    }
}

impl FFontPage {
    /// Convert distance field alpha to the grayscale channel sampled by the material.
    fn read(
        bytes: &[u8],
        package: &FPackage,
        item: &core_uobject::resource::FObjectExport,
        hash: blake3::Hash,
        id: i32,
    ) -> Result<Self, String> {
        let tags =
            FPropertyTag::read(bytes, package, item).map_err(|e| format!("Page tags: {e}"))?;
        let compression = tags
            .iter()
            .find(|t| t.name == "CompressionSettings")
            .map(|t| package.names.resolve(&mut FArchive::new(t.data)))
            .transpose()
            .map_err(|e| format!("Page compression: {e}"))?;
        let page = UTexture2D::page_source(bytes, package, item)
            .map_err(|e| format!("Page source: {e}"))?;
        let mut image =
            image_wrapper::FImage::decode(&page.image).map_err(|e| format!("Font image: {e}"))?;
        let extent = [image.width, image.height];
        let mut key = blake3::Hasher::new();
        key.update(hash.as_bytes());
        key.update(&id.to_le_bytes());
        let source = FMaterialTextureData::load_image(*key.finalize().as_bytes(), || {
            if compression.as_deref() == Some("TC_DistanceFieldFont") {
                for pixel in &mut image.pixels {
                    let alpha = pixel[3];
                    *pixel = [alpha, alpha, alpha, 255];
                }
                Ok((image, false, page.generate_mips))
            } else {
                Ok((image, page.srgb, page.generate_mips))
            }
        })
        .map_err(|e| format!("Font mips: {e}"))?;
        Ok(Self { extent, source })
    }
}
