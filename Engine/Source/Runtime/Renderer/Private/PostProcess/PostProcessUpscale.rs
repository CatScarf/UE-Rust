use rhi::EUpscaleMethod;

/// Convert scalability quality to the desktop spatial filter.
pub fn get_upscale_method(quality: u32) -> EUpscaleMethod {
    match quality {
        0 => EUpscaleMethod::Nearest,
        1 => EUpscaleMethod::Bilinear,
        2 => EUpscaleMethod::Directional,
        3 => EUpscaleMethod::CatmullRom,
        4 => EUpscaleMethod::Lanczos,
        _ => EUpscaleMethod::Gaussian,
    }
}
