use core_uobject::{package::FPackage, property::FPropertyTag};
use render_assets::texture::{FHalfFloatTextureData, UTexture2D};

#[derive(Clone, Debug, PartialEq)]
pub struct UTextureLightProfile {
    pub brightness: f32,
    pub texture_multiplier: f32,
    pub data: FHalfFloatTextureData,
}

impl UTextureLightProfile {
    /// Decode scalar photometric metadata and raw half-float IES slices from an asset package.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("Light profile package: {e}"))?;
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing light profile export")?;
        if package.object(asset.class) != Ok("TextureLightProfile") {
            return Err("Expected TextureLightProfile asset".into());
        }
        let tags = FPropertyTag::read(bytes, &package, asset)
            .map_err(|e| format!("Light profile properties: {e}"))?;
        let mut profile = Self {
            brightness: -1.,
            texture_multiplier: 1.,
            data: UTexture2D::half_float_source(bytes)
                .map_err(|e| format!("Light profile source: {e}"))?,
        };
        for tag in &tags {
            let target = match tag.name.as_str() {
                "Brightness" => &mut profile.brightness,
                "TextureMultiplier" => &mut profile.texture_multiplier,
                _ => continue,
            };
            if tag.types.first().map(String::as_str) != Some("FloatProperty") {
                return Err(format!("Expected float light profile {}", tag.name));
            }
            let value = f32::from_le_bytes(
                tag.data
                    .try_into()
                    .map_err(|e| format!("Light profile {}: {e}", tag.name))?,
            );
            if !value.is_finite() {
                return Err(format!("Non-finite light profile {}", tag.name));
            }
            *target = value;
        }
        Ok(profile)
    }
}
