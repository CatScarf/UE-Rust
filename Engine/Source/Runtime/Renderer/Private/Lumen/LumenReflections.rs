use rhi::{FRHIReflectionDenoiserParameters, FRHIReflectionParameters};
use ue_engine::{EReflectionMethod, EViewModeIndex, FSceneView};

/// Select opaque Lumen reflection defaults, leaving independent screen reflections uncompressed.
fn denoiser_parameters(view: &FSceneView) -> FRHIReflectionDenoiserParameters {
    let settings = &view.post_process;
    let c = &settings.lumen_reflections;
    let max_frames = c.max_frames.max(1.);
    let lumen = settings.reflection_method == EReflectionMethod::Lumen;
    FRHIReflectionDenoiserParameters {
        max_frames,
        neighborhood_clamp_scale: c.neighborhood_clamp_scale,
        history_distance_threshold: c.history_distance_threshold,
        inverse_tonemap_range: if lumen && c.tonemap_range > 0. {
            c.tonemap_range.recip()
        } else {
            0.
        },
        depth_weight_scale: c.depth_weight_scale,
        kernel_radius: if c.bilateral { c.kernel_radius } else { 0. },
        num_samples: c.num_samples,
        max_disocclusion_frames: (c.max_disocclusion_frames as f32).clamp(0., max_frames),
        smooth_bias: if lumen { c.smooth_bias } else { 0. },
        reconstruction_radius: c.reconstruction_radius,
        reconstruction_roughness_scale: c.reconstruction_roughness_scale,
        reconstruction_min_weight: c.reconstruction_min_weight.max(0.),
    }
}

/// Select dedicated reflection rays independently of diffuse global illumination.
pub(super) fn parameters(
    view: &FSceneView,
    deferred: bool,
    traversal: rhi::FRHILumenRayTracingSettings,
    scene_view: ue_engine::scalability::FLumenSceneViewSettings,
) -> Option<FRHIReflectionParameters> {
    if !deferred || view.mode != EViewModeIndex::Lit {
        return None;
    }
    let settings = &view.post_process;
    let c = &settings.lumen_reflections;
    let lumen = settings.reflection_method == EReflectionMethod::Lumen;
    let screen_traces = c.screen_traces && settings.lumen_reflections_screen_traces;
    let (roughness, intensity, iterations) = match settings.reflection_method {
        EReflectionMethod::Lumen => (
            c.max_roughness(settings.lumen_max_roughness_to_trace_reflections),
            1.,
            if screen_traces {
                c.screen_iterations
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
    let culling = super::ray_tracing_instance_culling::FRayTracingCullingParameters::from_settings(
        view, scene_view,
    );
    let distant_enabled = lumen
        && screen_traces
        && culling.mode != super::ray_tracing_instance_culling::ECullingMode::Disabled
        && (c.distant_screen_traces == 2 || (c.distant_screen_traces != 0 && !culling.far_field));
    Some(FRHIReflectionParameters {
        distant_screen_trace: distant_enabled.then_some(rhi::FRHIDistantScreenTraceParameters {
            start_distance: culling.radius,
            max_trace_distance: c.distant_max_trace_distance,
            depth_threshold: c.distant_depth_threshold,
            step_offset_bias: c.distant_step_offset_bias,
        }),
        traversal,
        hardware: rhi::FRHIReflectionHardwareRayTracing {
            bias: c.hardware_ray_bias,
            normal_bias: c.hardware_normal_bias,
            pullback: c.hardware_pullback,
            high_res_surface: c.high_res_surface,
            surface_cache_feedback: lumen && c.surface_cache_feedback,
        },
        denoiser: denoiser_parameters(view),
        sample_scene_color: lumen
            && ((c.sample_scene_color != 0 && screen_traces) || c.sample_scene_color == 2),
        scene_color_relative_depth_thickness: c.sample_scene_depth,
        scene_color_normal_threshold: c.sample_scene_normal.clamp(0., 180.).to_radians().cos(),
        relative_depth_thickness: c.relative_depth_thickness,
        screen_minimum_occupancy: c.screen_minimum_occupancy,
        history_depth_thickness: c.history_depth_thickness,
        sampling_bias: c.sampling_bias,
        max_ray_intensity: c.max_ray_intensity.max(0.),
        max_ray_directions: c.max_ray_directions.max(1) as u32,
        contrast: c.contrast.clamp(0.001, 1.),
        specular_scale: c.specular_scale.max(0.),
        temporal: !lumen || c.temporal,
        reconstruction_samples: if lumen {
            c.sample_count(settings.lumen_reflection_quality)
        } else {
            0
        },
        trace_factor: if lumen {
            c.trace_factor(settings.lumen_reflection_quality)
        } else {
            [1, 1]
        },
        world_trace_distance: if settings.reflection_method == EReflectionMethod::Lumen {
            settings.lumen_max_trace_distance.clamp(0.01, 1048576.)
        } else {
            0.
        },
        max_roughness: roughness.min(1.),
        foliage_roughness: c.foliage_roughness,
        fade_length: if lumen {
            c.fade_length.clamp(0.001, 1.)
        } else {
            0.1
        },
        intensity: intensity.min(1.),
        iterations,
    })
}
