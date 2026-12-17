use rhi::FRHIEyeAdaptationParameters;
use ue_engine::{EAutoExposureMethod, EViewModeIndex, FSceneView};

/// Match the EV rate at the boundary between the two adaptation regimes.
fn exponential_slope(speed: f32, distance: f32) -> f32 {
    const INTERVAL: f32 = 1. / 60.;
    if speed <= 0. || distance <= 0. {
        return 0.;
    }
    let seconds = distance / speed.max(0.001);
    let response = 1. - (-INTERVAL * speed).exp2();
    if response > 0. {
        INTERVAL / (response * seconds)
    } else {
        0.
    }
}

/// Select the histogram bounds in log luminance before computing the affine mapping.
fn histogram_range(minimum: f32, maximum: f32, luminance_max: f32) -> [f32; 2] {
    let offset = luminance_max.log2();
    let high = maximum + offset;
    [(minimum + offset).min(high - 1.), high]
}

/// Translate blended camera and volume settings into scene-referred luminance and stop ranges.
pub fn parameters(
    view: &FSceneView,
    deferred: bool,
    quality: ue_engine::scalability::FQualityLevels,
) -> Option<FRHIEyeAdaptationParameters> {
    let settings = &view.post_process;
    if !deferred || view.mode != EViewModeIndex::Lit {
        return None;
    }
    let high = settings.auto_exposure_high_percent.clamp(1., 99.) * 0.01;
    let low = (settings.auto_exposure_low_percent.clamp(1., 99.) * 0.01).min(high);
    let controls = quality.eye_adaptation;
    let luminance_max = controls.luminance_max(settings.extended_luminance_range);
    let brightness = |v: f32| {
        let white = if settings.extended_luminance_range {
            luminance_max * v.exp2()
        } else {
            v
        };
        0.18 * white.max(0.)
    };
    let manual = settings.auto_exposure_method == EAutoExposureMethod::Manual;
    let (lower, upper) = if manual {
        let fixed = settings.manual_exposure_luminance(luminance_max) * 0.18;
        (fixed, fixed)
    } else {
        let upper = brightness(settings.auto_exposure_max_brightness);
        let lower = brightness(settings.auto_exposure_min_brightness).min(upper);
        (lower, upper)
    };
    let log_range = histogram_range(
        settings.histogram_log_min,
        settings.histogram_log_max,
        luminance_max,
    );
    let start_distance = controls.start_distance();
    let speed = [
        settings.auto_exposure_speed_up,
        settings.auto_exposure_speed_down,
    ];
    let force_target = manual
        || settings.auto_exposure_min_brightness >= settings.auto_exposure_max_brightness
        || speed.iter().any(|&s| s < 0.);
    let gain = settings.bloom_intensity.max(0.) * settings.bloom_gaussian_intensity.max(0.) / 6.;
    let stages = if gain > 0. {
        [0, 3, 3, 4, 5, 6][quality.bloom_quality.min(5) as usize]
    } else {
        0
    };
    let kernels = std::array::from_fn(|i| {
        let [r, g, b] = settings.bloom_tints[i].map(|c| c * gain);
        [
            r,
            g,
            b,
            settings.bloom_sizes[i].max(0.) * settings.bloom_size_scale.max(0.),
        ]
    });
    let has_lut = settings.color_grading_lut.is_some();
    let lut_intensity = if has_lut {
        settings.color_grading_intensity.clamp(0., 1.)
    } else {
        0.
    };
    let chromatic_aberration = if settings.chromatic_aberration_start_offset < 1. - 1e-4 {
        let start = settings.chromatic_aberration_start_offset.max(0.);
        let offset = settings.scene_fringe_intensity.max(0.) * 0.01;
        let multiplier = 1. / (1. - start);
        let scale_r = 0.007 * (611.3 - 464.3) * offset * multiplier;
        let scale_g = 0.007 * (549.1 - 464.3) * offset * multiplier;
        [scale_r, scale_g, start]
    } else {
        [0.; 3]
    };
    let has_dirt = settings.bloom_dirt_mask.is_some()
        && settings.bloom_dirt_mask_intensity > 0.
        && settings.bloom_intensity > 0.
        && stages > 0;
    let bloom_dirt_mask_tint = if has_dirt {
        settings
            .bloom_dirt_mask_tint
            .map(|c| (c * settings.bloom_dirt_mask_intensity / settings.bloom_intensity).max(0.))
    } else {
        [0.; 3]
    };
    let lens_flares = (settings.lens_flare_intensity > 0.
        && settings.bloom_intensity > 0.
        && settings.lens_flare_bokeh_size > 0.)
        .then_some(rhi::FRHILensFlareParameters {
            intensity: settings.lens_flare_intensity * settings.bloom_intensity,
            tint: settings.lens_flare_tint,
            tints: settings.lens_flare_tints,
            bokeh_size: settings.lens_flare_bokeh_size,
            threshold: settings.lens_flare_threshold,
            bokeh_shape: settings.lens_flare_bokeh_shape.as_ref().map(|t| t.digest),
        });
    Some(FRHIEyeAdaptationParameters {
        editor_primitive_samples: quality.editor_primitive_samples,
        fxaa: crate::post_process_aa::get_fxaa_quality(&quality, view.realtime_update),
        upscale_method: crate::post_process_upscale::get_upscale_method(quality.upscale_quality),
        upscale_softness: f32::from_bits(quality.upscale_softness_bits),
        color_grading: crate::combine_luts::parameters(settings),
        color_correction: rhi::FRHIColorCorrectionParameters {
            operators: settings.color_grading,
            thresholds: [
                settings.color_correction_shadows_max,
                settings.color_correction_highlights_min,
                settings.color_correction_highlights_max,
                0.,
            ],
            white_balance: [
                settings.white_temp.max(1000.),
                settings.white_tint,
                f32::from(settings.is_temperature_white_balance),
                lut_intensity,
            ],
            grading_lut: [f32::from(has_lut), 0., 0., 0.],
        },
        color_grading_lut: settings.color_grading_lut.as_ref().map(|t| t.digest),
        scene_color_tint: settings.scene_color_tint,
        chromatic_aberration,
        bloom_dirt_mask: has_dirt
            .then_some(settings.bloom_dirt_mask.as_ref())
            .flatten()
            .map(|t| t.digest),
        bloom_dirt_mask_tint,
        compensation_settings: settings.auto_exposure_bias.exp2(),
        compensation_curve: settings.auto_exposure_bias_curve.map(|curve| {
            rhi::FRHIExposureCompensationCurve {
                samples: curve.samples,
                scale_bias: curve.scale_bias(),
                luminance_max,
            }
        }),
        bloom: rhi::FRHIBloomParameters {
            kernels,
            stages,
            threshold: settings.bloom_threshold,
            filter_scale: quality.filter_scale_milli as f32 * 0.001,
        },
        percentiles: [low, high],
        luminance: [lower, upper],
        log_range,
        speed,
        luminance_weights: controls.luminance_weights(),
        black_influence: controls.black_influence(),
        start_distance,
        slopes: speed.map(|s| exponential_slope(s, start_distance)),
        force_target,
        lens_flares,
        motion_blur: None,
    })
}
