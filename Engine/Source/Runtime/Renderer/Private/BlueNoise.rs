use rhi::FBlueNoiseTexture;
use std::sync::OnceLock;

static NOISE: OnceLock<Result<Option<FBlueNoiseTexture>, String>> = OnceLock::new();

/// Resolve the mounted sequence once for all scene views.
pub fn vector_texture() -> Result<Option<&'static FBlueNoiseTexture>, String> {
    NOISE
        .get_or_init(load)
        .as_ref()
        .map(Option::as_ref)
        .map_err(|e| format!("Load blue noise: {e}"))
}

/// Pack each square time slice in the native stacked order for unfiltered GPU loads.
fn load() -> Result<Option<FBlueNoiseTexture>, String> {
    let Some(root) = std::env::var_os("UE_ENGINE_DIR").filter(|r| !r.is_empty()) else {
        return Ok(None);
    };
    let Some(image) =
        ue_engine::default_textures::FDefaultTextures::blue_noise_vec2(std::path::Path::new(&root))
            .map_err(|e| format!("Resolve BlueNoiseVec2: {e}"))?
    else {
        return Ok(None);
    };
    let (w, h) = (image.width, image.height);
    if !w.is_power_of_two()
        || !h.is_power_of_two()
        || h < w
        || h > 16384
        || w.checked_mul(h) != Some(image.pixels.len())
    {
        return Err(format!("Invalid blue noise array {w}x{h}"));
    }
    let scalar = ue_engine::default_textures::FDefaultTextures::blue_noise_scalar(
        std::path::Path::new(&root),
    )
    .map_err(|e| format!("Load scalar probe sampling texture: {e}"))?;
    if let Some(sequence) = &scalar
        && (sequence.width, sequence.height, sequence.pixels.len()) != (w, h, image.pixels.len())
    {
        return Err(format!(
            "Scalar sequence {}x{} does not match vector noise {w}x{h}",
            sequence.width, sequence.height
        ));
    }
    let texels = image
        .pixels
        .iter()
        .enumerate()
        .map(|(index, &[_, g, r, _])| {
            let value = scalar
                .as_ref()
                .map_or(0, |sequence| sequence.pixels[index][2]);
            [r, g, value, if scalar.is_some() { 255 } else { 0 }]
        })
        .collect();
    Ok(Some(FBlueNoiseTexture {
        extent: [w as u32, h as u32],
        texels,
    }))
}
