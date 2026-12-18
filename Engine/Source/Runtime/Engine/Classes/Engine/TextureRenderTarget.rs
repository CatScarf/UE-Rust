use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

/// Base metadata shared across UE 6 render target texture resources.
#[derive(Clone, Debug, PartialEq)]
pub struct UTextureRenderTarget {
    pub target_gamma: f32,
    pub needs_two_copies: bool,
    pub can_create_uav: bool,
    pub target_array_slices_independently: bool,
    pub srgb: bool,
    pub compression_settings: String,
    pub mip_gen_settings: String,
}

impl Default for UTextureRenderTarget {
    /// Construct a linear render target base with default gamma and UAV disabled.
    fn default() -> Self {
        Self {
            target_gamma: 0.,
            needs_two_copies: false,
            can_create_uav: false,
            target_array_slices_independently: false,
            srgb: true,
            compression_settings: "TC_Default".to_owned(),
            mip_gen_settings: "TMGS_NoMipmaps".to_owned(),
        }
    }
}

impl UTextureRenderTarget {
    /// Extract base render target properties from tagged package fields.
    pub fn from_tags(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut out = Self::default();
        if let Some(tag) = tags.iter().find(|t| t.name == "TargetGamma") {
            let bytes: [u8; 4] = tag
                .data
                .try_into()
                .map_err(|_| "TargetGamma: expected 4 bytes".to_owned())?;
            out.target_gamma = f32::from_le_bytes(bytes);
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "SRGB") {
            out.srgb = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bNeedsTwoCopies") {
            out.needs_two_copies = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bCanCreateUAV") {
            out.can_create_uav = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "CompressionSettings") {
            out.compression_settings = package
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("CompressionSettings: {e}"))?;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "MipGenSettings") {
            out.mip_gen_settings = package
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("MipGenSettings: {e}"))?;
        }
        Ok(out)
    }

    /// Populate base metadata from unversioned asset registry tag pairs.
    pub fn from_asset_tags(tags: &std::collections::BTreeMap<String, String>) -> Self {
        let mut out = Self::default();
        if let Some(v) = tags.get("SRGB") {
            out.srgb = v.eq_ignore_ascii_case("true");
        }
        if let Some(v) = tags.get("CompressionSettings") {
            out.compression_settings.clone_from(v);
        }
        if let Some(v) = tags.get("MipGenSettings") {
            out.mip_gen_settings.clone_from(v);
        }
        if let Some(v) = tags.get("TargetGamma")
            && let Ok(gamma) = v.parse::<f32>()
            && gamma.is_finite()
        {
            out.target_gamma = gamma;
        }
        out
    }

    /// Compute the effective display gamma using UE's override and format fallback.
    pub fn display_gamma(&self, is_float: bool) -> f32 {
        if self.target_gamma > 0. {
            self.target_gamma
        } else if is_float || !self.srgb {
            1.
        } else {
            2.2
        }
    }
}
