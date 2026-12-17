use image_wrapper::FImage;
use render_assets::texture::{FHalfFloatTextureData, UTexture2D};
use std::path::{Component, Path};
use ue_core::config::FConfigFile;

/// Resolve engine texture assets from the same configuration layer as the source packages.
pub struct FDefaultTextures;

impl FDefaultTextures {
    /// Decode the external two-component noise sequence without projecting it through sRGB.
    pub fn blue_noise_vec2(root: &Path) -> Result<Option<FImage>, String> {
        Self::noise(root, "BlueNoiseVec2TextureName")
            .map_err(|e| format!("Resolve vector sequence: {e}"))
    }

    /// Load the independent scalar sequence used by stochastic probe interpolation.
    pub fn blue_noise_scalar(root: &Path) -> Result<Option<FImage>, String> {
        Self::noise(root, "BlueNoiseScalarTextureName")
            .map_err(|e| format!("Resolve scalar sequence: {e}"))
    }

    /// Load the GGX linearly transformed cosine matrix lookup table from engine content.
    pub fn ggx_ltc_mat(root: &Path) -> Result<Option<FHalfFloatTextureData>, String> {
        Self::ltc(root, "GGX_LTCMat").map_err(|e| format!("Resolve LTC matrix LUT: {e}"))
    }

    /// Load the GGX linearly transformed cosine amplitude lookup table from engine content.
    pub fn ggx_ltc_amp(root: &Path) -> Result<Option<FHalfFloatTextureData>, String> {
        Self::ltc(root, "GGX_LTCAmp").map_err(|e| format!("Resolve LTC amplitude LUT: {e}"))
    }

    /// Read a raw half-float lookup table under Content/EngineMaterials/LTC without clamping.
    fn ltc(root: &Path, name: &str) -> Result<Option<FHalfFloatTextureData>, String> {
        let file = root
            .join("Content/EngineMaterials/LTC")
            .join(name)
            .with_extension("uasset");
        if !file
            .try_exists()
            .map_err(|e| format!("Lookup {}: {e}", file.display()))?
        {
            return Ok(None);
        }
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        UTexture2D::half_float_source(&bytes)
            .map(Some)
            .map_err(|e| format!("Decode LTC {name}: {e}"))
    }

    /// Resolve a configured sequence through the engine content mount.
    fn noise(root: &Path, key: &str) -> Result<Option<FImage>, String> {
        let path = root.join("Config/BaseEngine.ini");
        let Some(config) =
            FConfigFile::optional(&path).map_err(|e| format!("Engine texture settings: {e}"))?
        else {
            return Ok(None);
        };
        let Some(&reference) = config.values("/Script/Engine.Engine", key).last() else {
            return Ok(None);
        };
        if reference.is_empty() || reference.eq_ignore_ascii_case("none") {
            return Ok(None);
        }
        let reference = reference.trim_matches('"');
        let package = reference
            .split_once('.')
            .map_or(reference, |(package, _)| package);
        let relative = package
            .strip_prefix("/Engine/")
            .ok_or_else(|| format!("Unmapped blue noise package {reference}"))?;
        if relative.is_empty()
            || !Path::new(relative)
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("Invalid noise asset path {package}"));
        }
        let file = root.join("Content").join(relative).with_extension("uasset");
        let bytes = std::fs::read(&file).map_err(|e| format!("Read {}: {e}", file.display()))?;
        let source = crate::materials::texture::UTexture2D::source(&bytes)
            .map_err(|e| format!("Read blue noise source {reference}: {e}"))?;
        FImage::decode(&source)
            .map(Some)
            .map_err(|e| format!("Decode {reference}: {e}"))
    }
}
