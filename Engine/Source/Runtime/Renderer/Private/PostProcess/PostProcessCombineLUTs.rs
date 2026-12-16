use rhi::FRHIColorGradingParameters;
use ue_engine::FPostProcessSettings;

/// Map sRGB Filmic scene colors into normalized, texel-centered lookup coordinates.
pub fn lut_shaper_params(size: u32) -> [f32; 3] {
    let n = size as f32;
    let range = 14_f32;
    let grey = 444. / 1023.;
    let middle = 0.18_f32;
    let scale = (n - 1.) / n;
    let offset = 0.5 / n;
    [
        (-grey * range).exp2() * middle,
        scale / range,
        (grey - middle.log2() / range) * scale + offset,
    ]
}

/// Preserve the film pivot and the two chromatic controls in display-independent units.
pub fn parameters(settings: &FPostProcessSettings) -> FRHIColorGradingParameters {
    FRHIColorGradingParameters {
        curve: [
            settings.film_slope,
            settings.film_toe,
            settings.film_shoulder,
            settings.film_black_clip,
        ],
        white_clip: settings.film_white_clip,
        blue_correction: settings.blue_correction.clamp(0., 1.),
        expand_gamut: settings.expand_gamut.max(0.),
        tone_curve_amount: settings.tone_curve_amount.clamp(0., 1.),
        shaper: lut_shaper_params(FRHIColorGradingParameters::LUT_SIZE),
        lut_max: 1.05,
    }
}
