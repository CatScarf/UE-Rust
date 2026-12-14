use rhi::FRHIReflectionParameters;
use ue_engine::{EReflectionMethod, EViewModeIndex, FSceneView};

/// Select dedicated reflection rays independently of diffuse global illumination.
pub(super) fn parameters(view: &FSceneView, deferred: bool) -> Option<FRHIReflectionParameters> {
    if !deferred || view.mode != EViewModeIndex::Lit {
        return None;
    }
    let settings = &view.post_process;
    let (roughness, intensity, iterations) = match settings.reflection_method {
        EReflectionMethod::Lumen if settings.lumen_reflections_screen_traces => {
            (settings.lumen_max_roughness_to_trace_reflections, 1., 50)
        }
        EReflectionMethod::ScreenSpace if settings.screen_space_reflection_quality > 0. => {
            let quality = settings.screen_space_reflection_quality.clamp(0., 100.);
            (
                settings.screen_space_reflection_max_roughness,
                settings.screen_space_reflection_intensity * 0.01,
                quality.ceil() as u32,
            )
        }
        _ => return None,
    };
    if !(roughness > 0. && intensity > 0.) {
        return None;
    }
    Some(FRHIReflectionParameters {
        max_roughness: roughness.min(1.),
        fade_length: 0.1,
        intensity: intensity.min(1.),
        iterations,
    })
}
