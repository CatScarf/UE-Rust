use rhi::FRHIReflectionParameters;
use ue_engine::{EReflectionMethod, EViewModeIndex, FSceneView};

/// Select dedicated reflection rays independently of diffuse global illumination.
pub(super) fn parameters(view: &FSceneView, deferred: bool) -> Option<FRHIReflectionParameters> {
    if !deferred || view.mode != EViewModeIndex::Lit {
        return None;
    }
    let settings = &view.post_process;
    let (roughness, intensity, iterations) = match settings.reflection_method {
        EReflectionMethod::Lumen => (
            settings.lumen_max_roughness_to_trace_reflections,
            1.,
            if settings.lumen_reflections_screen_traces {
                50
            } else {
                0
            },
        ),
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
    let reconstruction_samples = if settings.reflection_method == EReflectionMethod::Lumen {
        (5. * settings.lumen_reflection_quality)
            .round()
            .clamp(5., 64.) as u32
    } else {
        0
    };
    Some(FRHIReflectionParameters {
        reconstruction_samples,
        downsample: settings.reflection_method == EReflectionMethod::Lumen
            && settings.lumen_reflection_quality <= 0.25,
        world_trace_distance: if settings.reflection_method == EReflectionMethod::Lumen {
            settings.lumen_max_trace_distance.clamp(0.01, 1048576.)
        } else {
            0.
        },
        max_roughness: roughness.min(1.),
        fade_length: 0.1,
        intensity: intensity.min(1.),
        iterations,
    })
}
