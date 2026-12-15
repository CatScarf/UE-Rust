use rhi::FRHIEyeAdaptationParameters;
use ue_engine::{EViewModeIndex, FSceneView};

/// Translate blended camera and volume settings into scene-referred luminance and stop ranges.
pub(super) fn parameters(view: &FSceneView, deferred: bool) -> Option<FRHIEyeAdaptationParameters> {
    let settings = &view.post_process;
    if !deferred || view.mode != EViewModeIndex::Lit || !settings.histogram_exposure {
        return None;
    }
    let high = settings.auto_exposure_high_percent.clamp(1., 99.) * 0.01;
    let low = (settings.auto_exposure_low_percent.clamp(1., 99.) * 0.01).min(high);
    let brightness = |v: f32| {
        let white = if settings.extended_luminance_range {
            v.exp2()
        } else {
            v
        };
        0.18 * white.max(0.)
    };
    let upper = brightness(settings.auto_exposure_max_brightness);
    let lower = brightness(settings.auto_exposure_min_brightness).min(upper);
    let max_log = settings.histogram_log_max;
    Some(FRHIEyeAdaptationParameters {
        percentiles: [low, high],
        luminance: [lower, upper],
        log_range: [settings.histogram_log_min.min(max_log - 1.), max_log],
        speed: [
            settings.auto_exposure_speed_up,
            settings.auto_exposure_speed_down,
        ],
    })
}
