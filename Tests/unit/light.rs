use core_uobject::property::FPropertyTag;
use ue_core::{color::FLinearColor, transform::FQuat};
use ue_engine::directional_light::UDirectionalLightComponent;

/// Exercise the planet transforms, minimum observer radius and absorption profile.
fn check_atmosphere_setup(sky: &ue_engine::sky_atmosphere::USkyAtmosphereComponent) {
    use ue_engine::sky_atmosphere::ESkyAtmosphereTransformMode;
    use ue_engine::sky_atmosphere_common_data::FAtmosphereSetup;
    let mut stream = ue_core::random_stream::FRandomStream::new(0xde4d_c0de_u32 as i32);
    let first = stream.get_unsigned_int();
    stream.reset();
    assert_eq!(stream.get_current_seed(), stream.get_initial_seed());
    assert_eq!(
        stream.get_fraction().to_bits(),
        (f32::from_bits(0x3f80_0000 | (first >> 9)) - 1.).to_bits()
    );
    let mut setup = FAtmosphereSetup::new(sky, [0.; 3]);
    assert_eq!(
        setup.planet_center_km,
        [0., 0., -f64::from(sky.bottom_radius)]
    );
    let zenith = setup.get_transmittance_at_ground_level([0., 0., 1.]);
    let horizon = setup.get_transmittance_at_ground_level([1., 0., 0.]);
    assert!(
        zenith
            .iter()
            .zip(horizon)
            .all(|(&direct, grazing)| { (0.0..=1.0).contains(&direct) && direct >= grazing })
    );
    let limited = FAtmosphereSetup {
        transmittance_min_light_elevation_angle: 0.,
        ..setup
    };
    assert_eq!(
        limited.get_transmittance_at_ground_level([0., 0., -1.]),
        horizon
    );
    let observer = setup.sky_camera_position([0., 0., -1500.]);
    assert!((observer[2] - sky.bottom_radius - 0.005).abs() < 0.001);
    let frame = FAtmosphereSetup::sky_view_lut_referential(observer, [0., 0., 1.]);
    assert_eq!(frame, [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
    for (height, expected) in [(10., 0.), (17.5, 0.5), (25., 1.), (32.5, 0.5), (40., 0.)] {
        assert!((setup.absorption_density(height) - expected).abs() < 1e-6);
    }
    let location = [100_000., -100_000., 200_000.];
    setup.update_transform(
        location,
        ESkyAtmosphereTransformMode::PlanetTopAtComponentTransform,
    );
    assert!((setup.planet_center_km[2] + f64::from(sky.bottom_radius) - 2.).abs() < 1e-6);
    setup.update_transform(
        location,
        ESkyAtmosphereTransformMode::PlanetCenterAtComponentTransform,
    );
    assert!((setup.planet_center_km[2] - 2.).abs() < 1e-6);
    let horizon = FAtmosphereSetup::sky_view_lut_referential([0., 1., 0.], [1., 0., 0.]);
    assert_eq!(horizon, [[1., 0., 0.], [0., 0., 1.], [0., 1., 0.]]);
}

/// Apply a saved quality level and override the group budget before applying volume speed.
pub fn scalability() {
    let mut settings = ue_engine::scalability::FQualityLevels::default();
    assert_eq!(settings.probe_budget(1.), 150);
    let Ok(config)=ue_core::config::FConfigFile::parse(
        b"[ScalabilityGroups]\nsg.GlobalIlluminationQuality=2\nsg.PostProcessQuality=1\nsg.ShadowQuality=2\n[ShadowQuality@2]\nr.VolumetricFog.GridPixelSize=12\nr.VolumetricFog.Filtering.Quality=2\nr.VolumetricFog.HistoryMissSupersampleCount=7\nr.VolumetricFog.HistoryWeight=0.875\n[PostProcessQuality@1]\nr.Filter.SizeScale=0.75\nr.AutoExposure.LuminanceMethod=1\nr.EyeAdaptation.LensAttenuation=0.65\nr.EyeAdaptation.BlackHistogramBucketInfluence=0.25\nr.EyeAdaptation.ExponentialTransitionDistance=2.5 ; EV\n[GlobalIlluminationQuality@2]\nr.Lumen.ScreenProbeGather.RadianceCache.NumProbesToTraceBudget=81\nr.Lumen.ScreenProbeGather.HistoryFix.NumSamples=9\nr.Lumen.ScreenProbeGather.HistoryFix.KernelRadius=12\nr.Lumen.ScreenProbeGather.ShortRangeAO.HorizonSearch.SliceCount=1\nr.Lumen.ScreenProbeGather.Temporal.MaxFramesAccumulated=12\nr.Lumen.ScreenProbeGather.Temporal.FastUpdateModeUseNeighborhoodClamp=1\n")
        else {panic!("Invalid scalability fixture")};
    if let Err(e) = settings
        .load_state(&config)
        .and_then(|()| settings.apply_group(&config))
    {
        panic!("Load GI profile: {e}");
    }
    assert_eq!(settings.volumetric_fog.grid_pixel_size, 12);
    assert_eq!(settings.volumetric_fog.grid_size_z, 64);
    assert_eq!(settings.volumetric_fog.filtering_quality, 2);
    assert_eq!(settings.volumetric_fog.history_weight(), 0.875);
    assert_eq!(settings.volumetric_fog.history_miss_supersample_count, 8);
    assert_eq!(settings.bloom_quality, 4);
    assert_eq!(settings.filter_scale_milli, 750);
    let exposure = settings.eye_adaptation;
    assert_eq!(exposure.luminance_weights(), [0.3, 0.59, 0.11]);
    assert_eq!(exposure.black_influence(), 0.25);
    assert_eq!(exposure.start_distance(), 2.5);
    assert!((exposure.luminance_max(true) - 1.2).abs() < 1e-6);
    assert_eq!(exposure.luminance_max(false), 1.);
    let gather = settings.gather;
    assert_eq!(gather.horizon(), [1., 3., 0.3, 1.]);
    assert_eq!(
        gather.spatial_filter(),
        [4., 0.4, 1000., 10_f32.to_radians(), 10., -2.]
    );
    let Ok(layer)=ue_core::config::FConfigFile::parse(
        b"[SystemSettings]\nr.Lumen.ScreenProbeGather.SpatialFilter.DisocclusionMaxFrames=0\nr.Lumen.ScreenProbeGather.SpatialFilter.DisocclusionFraction=0.25\nr.Lumen.ScreenProbeGather.SpatialFilterMaxRadianceHitAngle=220\nr.Lumen.ScreenProbeGather.MaxRayIntensity=24\nr.Lumen.ScreenProbeGather.ScreenTraces.HZBTraversal.SkipFoliageHits=0\nr.Lumen.ScreenProbeGather.ScreenTraces.HZBTraversal.FullResDepth=0\nr.Lumen.ScreenProbeGather.ScreenTraces.HZBTraversal.MaxIterations=96\nr.Lumen.ScreenProbeGather.ScreenTraces.HZBTraversal.NumThicknessStepsToDetermineCertainty=7\nr.Lumen.ScreenProbeGather.Temporal.RelativeSpeedDifferenceToConsiderLightingMoving=0.02\n"
    ) else {panic!("Invalid spatial filter fixture")};
    let mut tuned = settings;
    assert!(tuned.apply_section(&layer, "SystemSettings").is_ok());
    assert_eq!(
        tuned.gather.spatial_filter(),
        [0., 0.25, 1000., std::f32::consts::PI, 24., -2.]
    );
    let defaults = gather.screen_tracing(true);
    assert!(defaults.full_resolution && defaults.skip_foliage && defaults.enabled);
    assert_eq!(defaults.certainty_steps, 0);
    assert!(!gather.screen_tracing(false).enabled);
    let trace = tuned.gather.screen_tracing(true);
    assert!(!trace.full_resolution && !trace.skip_foliage);
    assert_eq!((trace.certainty_steps, trace.iterations), (7, 96));
    assert_eq!(trace.relative_speed, 0.02);
    let Ok(sky)=ue_core::config::FConfigFile::parse(b"[SystemSettings]\nr.Lumen.SkylightPrefilterMipBias=17\nr.Lumen.SkylightLeaking.Roughness=0.625\nr.Lumen.SkylightLeaking.ReflectionAverageAlbedo=-1\nr.Lumen.HeightFogOnGI=1\n[Override]\nr.Lumen.HeightFog=0\n") else {panic!("Invalid Lumen sky settings")};
    assert!(tuned.apply_section(&sky, "SystemSettings").is_ok());
    assert_eq!(tuned.lumen_tracing.skylight(), [16., 0.625, 0.]);
    assert!(tuned.lumen_tracing.sample_height_fog_on_gi());
    assert!(tuned.apply_section(&sky, "Override").is_ok());
    assert!(!tuned.lumen_tracing.sample_height_fog_on_gi());
    assert_eq!(gather.occlusion(0.25), [0.5, 1., 0.25, 0.7]);
    assert_eq!(
        gather.rough_specular(0.2).map(f32::from_bits),
        [0.2, 0.8, 0.8]
    );
    assert_eq!(gather.history_frames(4.), 6);
    assert_eq!(gather.history_fix(2), Some([2., 5., 12., 10000.]));
    assert!(gather.fast_clamp());
    assert_eq!(gather.distance_thresholds(), [0.01, 0.03]);
    assert_eq!(gather.normal_threshold(), None);
    assert_eq!(settings.downsample_factor, 32);
    assert_eq!(settings.probe_budget(1.5), 122);
    check_display_settings(settings);
}

/// Check non-realtime fallback, sample selection and the active rect within padded targets.
fn check_display_settings(mut settings: ue_engine::scalability::FQualityLevels) {
    use renderer::{post_process_aa::get_fxaa_quality, post_process_upscale::get_upscale_method};
    let Ok(config) = ue_core::config::FConfigFile::parse(
        b"[View]\nr.MSAA.CompositingSampleCount=3\nr.AntiAliasingMethod=4\nr.FXAA.Quality=4\nr.Upscale.Quality=3\n",
    ) else {
        panic!("Invalid display fixture");
    };
    if let Err(e) = settings.apply_section(&config, "View") {
        panic!("Read editor display settings: {e}");
    }
    assert_eq!(settings.editor_primitive_samples, 4);
    assert_eq!(get_fxaa_quality(&settings, true), None);
    assert_eq!(
        get_fxaa_quality(&settings, false),
        Some(rhi::EFXAAQuality::Q4)
    );
    let method = get_upscale_method(settings.upscale_quality);
    assert_eq!(method, rhi::EUpscaleMethod::CatmullRom);
    let active = [13, 7];
    let extent = [16, 8];
    let Ok(fxaa) = rhi::FFXAAParameters::new(active, extent) else {
        panic!("Rejected padded FXAA input");
    };
    let Ok(upscale) = rhi::FUpscaleParameters::new(active, extent, [20, 10], method, 1.) else {
        panic!("Rejected padded upscale input");
    };
    assert_eq!(fxaa.viewport_max, [12.5 / 16., 6.5 / 8.]);
    assert_eq!(fxaa.inverse_extent, upscale.input_inverse);
    assert_eq!(upscale.input_size, [13., 7.]);
    assert_eq!(upscale.output_inverse, [0.05, 0.1]);
    assert_eq!(std::mem::size_of_val(&fxaa), 48);
    assert_eq!(std::mem::size_of_val(&upscale), 48);
}

/// Verify a monotonic response, neutral middle gray and a one-stop exposure change.
pub fn film() {
    check_exposure_curve();
    assert_eq!(
        ue_engine::FPostProcessSettings::default().auto_exposure_bias,
        1.
    );
    let Ok(config) = ue_core::config::FConfigFile::parse(
        b"[/Script/Engine.RendererSettings]\nr.DefaultFeature.AutoExposure.Bias=0.0\nr.DynamicGlobalIlluminationMethod=1\nr.ReflectionMethod=2\n",
    ) else {
        panic!("Valid renderer settings rejected")
    };
    let Ok(mut settings) = ue_engine::FPostProcessSettings::from_config(&config) else {
        panic!("Valid exposure rejected")
    };
    assert!(settings.lumen_gi);
    let Ok(file)=ue_core::config::FConfigFile::parse(
        b"[SystemSettings]\nr.Lumen.Reflections.DownsampleCheckerboard=1\nr.Lumen.Reflections.MaxRoughnessToTraceClamp=0.25\nr.Lumen.HardwareRayTracing.PullbackBias=4\nr.Lumen.Reflections.HardwareRayTracing.NormalBias=0.25\nr.Lumen.Reflections.HiResSurface=0\n[ConsoleVariables]\nr.Lumen.Reflections.ScreenSpaceReconstruction.NumSamples=7\n"
    ) else { panic!("Valid reflection configuration could not be parsed") };
    let controls = ue_engine::FPostProcessSettings::from_config(&file);
    let Ok(controls) = controls else {
        panic!("Valid reflection configuration rejected")
    };
    assert_eq!(controls.lumen_reflections.trace_factor(0.25), [2, 1]);
    assert_eq!(controls.lumen_reflections.sample_count(1.5), 11);
    assert_eq!(controls.lumen_reflections.max_roughness(0.4), 0.25);
    assert_eq!(controls.lumen_reflections.foliage_roughness, 0.2);
    let hw = controls.lumen_reflections;
    assert_eq!(hw.hardware_pullback, 4.);
    assert_eq!(hw.hardware_normal_bias, 0.25);
    assert!(!hw.high_res_surface);
    assert!(hw.surface_cache_feedback);
    assert_eq!(
        settings.reflection_method,
        ue_engine::EReflectionMethod::ScreenSpace
    );
    use ue_engine::post_process_volume::{
        APostProcessVolume, FPostProcessOverrides, FVolumeBounds,
    };
    let mut volume = APostProcessVolume {
        bounds: Some(FVolumeBounds {
            center: [0.; 3],
            orientation: FQuat([0., 0., 0., 1.]),
            extent: [10.; 3],
            size: 8000.,
        }),
        overrides: FPostProcessOverrides {
            bloom_size_scale: Some(2.),
            tone_curve_amount: Some(0.),
            color_grading: std::array::from_fn(|i| (i == 8).then_some([0.6; 4])),
            color_correction_shadows_max: Some(0.15),
            bloom_tints: [Some([1.; 3]); 6],
            auto_exposure_bias: Some(2.),
            auto_exposure_low_percent: Some(30.),
            histogram_log_max: Some(8.),
            reflection_method: Some(ue_engine::EReflectionMethod::Lumen),
            lumen_max_roughness_to_trace_reflections: Some(0.8),
            lumen_max_trace_distance: Some(4000.),
            lumen_reflection_quality: Some(0.25),
            lumen_reflections_screen_traces: Some(false),
            lumen_final_gather_screen_traces: Some(false),
            lumen_skylight_leaking: Some(0.4),
            lumen_skylight_leaking_tint: Some([0.5, 0.25, 0., 1.]),
            lumen_full_skylight_leaking_distance: Some(500.),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut view = settings.clone();
    volume.apply([60., 0., 0.], &mut view);
    assert_eq!(view.bloom_size_scale, 3.);
    assert!((view.bloom_tints[0][0] - 0.67325).abs() < 0.00001);
    assert_eq!(view.tone_curve_amount, 0.5);
    assert_eq!(view.color_grading[8], [0.8; 4]);
    assert_eq!(view.color_grading[9], [0.; 4]);
    assert!((view.color_correction_shadows_max - 0.12).abs() < 1e-6);
    assert_eq!(view.auto_exposure_bias, 1.);
    assert_eq!(view.auto_exposure_low_percent, 20.);
    assert_eq!(view.histogram_log_max, 6.);
    assert_eq!(view.reflection_method, ue_engine::EReflectionMethod::Lumen);
    assert!(!view.lumen_reflections_screen_traces);
    assert!(!view.lumen_final_gather_screen_traces);
    assert_eq!(view.lumen_skylight_leaking, 0.2);
    assert_eq!(view.lumen_skylight_leaking_tint, [0.75, 0.625, 0.5, 1.]);
    assert_eq!(view.lumen_full_skylight_leaking_distance, 750.);
    assert_eq!(view.lumen_max_trace_distance, 12000.);
    assert!((view.lumen_max_roughness_to_trace_reflections - 0.6).abs() < 1e-6);
    volume.unbound = true;
    volume.apply([600., 0., 0.], &mut view);
    assert_eq!(view.auto_exposure_bias, 2.);
    assert_eq!(view.lumen_reflection_quality, 0.25);
    assert_eq!(view.film_slope, settings.film_slope);
    let grading = renderer::combine_luts::parameters(&view);
    assert_eq!(grading.tone_curve_amount, 0.);
    assert_eq!(grading.curve[0], settings.film_slope);
    let [black, scale, bias] = grading.shaper;
    let side = rhi::FRHIColorGradingParameters::LUT_SIZE as f32;
    for sample in 0..rhi::FRHIColorGradingParameters::LUT_SIZE {
        let encoded = sample as f32 / (side - 1.);
        let linear = 0.18 * ((encoded - 444. / 1023.) * 14.).exp2() - black;
        let address = (linear + black).log2() * scale + bias;
        assert!((address * side - (sample as f32 + 0.5)).abs() < 1e-5);
    }
    assert!((settings.film_curve(0.18) - 0.18).abs() < 0.0001);
    let table = settings.film_table();
    assert!(table.as_flattened().windows(2).all(|w| w[0] <= w[1]));
    assert_eq!(settings.film_curve(0.), 0.);
    let bright = settings.film_curve(0.36);
    settings.auto_exposure_bias = 1.;
    assert!((settings.film_curve(0.18) - bright).abs() < 0.0001);
    check_manual_physical_camera_exposure();
}

/// Verify UE6 physical camera calibration for AEM_Manual and active post-processing.
fn check_manual_physical_camera_exposure() {
    use ue_engine::post_process_volume::{APostProcessVolume, FPostProcessOverrides};
    use ue_engine::{EAutoExposureMethod, EViewModeIndex, FPostProcessSettings, FSceneView};
    assert_eq!(
        EAutoExposureMethod::parse("0"),
        Ok(EAutoExposureMethod::Histogram)
    );
    assert_eq!(
        EAutoExposureMethod::parse("AEM_Basic"),
        Ok(EAutoExposureMethod::Basic)
    );
    assert_eq!(
        EAutoExposureMethod::parse("AEM_Manual"),
        Ok(EAutoExposureMethod::Manual)
    );
    assert!(EAutoExposureMethod::parse("AEM_Invalid").is_err());
    let mut defaults = FPostProcessSettings::default();
    assert!((defaults.manual_exposure_luminance(1.) - 960.).abs() < 1e-3);
    defaults.auto_exposure_apply_physical_camera_exposure = false;
    assert_eq!(defaults.manual_exposure_luminance(1.), 1.);
    let volume = APostProcessVolume {
        unbound: true,
        priority: 1.,
        blend_weight: 1.,
        bounds: None,
        overrides: FPostProcessOverrides {
            auto_exposure_method: Some(EAutoExposureMethod::Manual),
            auto_exposure_bias: Some(12.),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut settings = FPostProcessSettings::default();
    volume.apply([0.; 3], &mut settings);
    let mut view = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 1280, 720), 0., 0., 1.);
    view.mode = EViewModeIndex::Lit;
    view.post_process = settings;
    let q = ue_engine::scalability::FQualityLevels::default();
    let Some(manual) = renderer::eye_adaptation::parameters(&view, true, q) else {
        panic!("Missing");
    };
    assert!(manual.force_target && (manual.luminance[0] - 960. * 0.18).abs() < 1e-2);
    assert_eq!(manual.luminance[0], manual.luminance[1]);
    assert!(
        ((manual.compensation_settings / (manual.luminance[0] / 0.18)) - 4096. / 960.).abs() < 1e-3
    );
    view.post_process.auto_exposure_method = EAutoExposureMethod::Basic;
    assert!(renderer::eye_adaptation::parameters(&view, true, q).is_some());
    view.mode = EViewModeIndex::Unlit;
    assert!(renderer::eye_adaptation::parameters(&view, true, q).is_none());
}

/// Exercise weighted asset sampling and the half-precision exposure curve texture.
fn check_exposure_curve() {
    use ue_engine::{curve_float::UCurveFloat, post_process_volume::FExposureCompensationCurve};
    let raw = concat!(
        "(EditorCurveData=(PreInfinityExtrap=RCCE_CycleWithOffset,PostInfinityExtrap=RCCE_Oscillate,",
        "Keys=((Time=-10,Value=-1,InterpMode=RCIM_Cubic,TangentWeightMode=RCTWM_WeightedLeave,LeaveTangentWeight=8),",
        "(Time=20,Value=1,TangentWeightMode=RCTWM_WeightedArrive,ArriveTangentWeight=8))))"
    );
    let Ok(Some(curve)) = UCurveFloat::from_config(raw) else {
        panic!("Load weighted metering curve")
    };
    assert!((curve.eval(5.)).abs() < 1e-5);
    assert!((curve.eval(-25.) + 2.).abs() < 1e-5);
    assert!((curve.eval(35.)).abs() < 1e-5);
    let Ok(table) = FExposureCompensationCurve::sample(&curve) else {
        panic!("Bake EV table")
    };
    assert_eq!([table.samples[0], table.samples[63]], [0x3800, 0x4000]);
    let [scale, bias] = table.scale_bias();
    assert!((-10. * scale + bias - 0.5 / 64.).abs() < 1e-6);
    assert!((20. * scale + bias - 63.5 / 64.).abs() < 1e-6);
}

/// Reject camera cuts while retaining a view translated by a matching world rebase.
fn check_camera_cut(view: &ue_engine::FSceneView) {
    use renderer::scene_view_state::FPreviousViewInfo;
    let prior = FPreviousViewInfo::capture(view, 1.);
    assert!(!prior.reset_camera(view, 1.));
    assert!(prior.reset_camera(view, 0.5));
    let mut next = view.clone();
    next.origin[0] += 10001.;
    assert!(prior.reset_camera(&next, 2.));
    next.origin_offset_this_frame = [10001., 0., 0.];
    assert!(!prior.reset_camera(&next, 2.));
    next.right = next.right.map(|value| -value);
    assert!(prior.reset_camera(&next, 2.));
}

/// Check the cosine kernel against uniform illumination and an axial beam.
pub fn sky_light() {
    use ue_engine::sky_light::{FSHVectorRGB3, USkyLightComponent};
    let Ok(mut light) = USkyLightComponent::from_fields(&[], 0) else {
        panic!("Default sky light rejected")
    };
    let white = [1.; 3];
    assert_eq!(light.radiance(-1., white), [0.; 3]);
    light.lower_solid = false;
    light.color = [1., 0.5, 0.25];
    light.intensity = 2.;
    let mut sh = FSHVectorRGB3::default();
    for axis in 0..3 {
        for sign in [-1., 1.] {
            let mut n = [0.; 3];
            n[axis] = sign;
            sh.add_diffuse(n, light.radiance(n[2], white), std::f32::consts::TAU / 3.);
        }
    }
    for (value, expected) in sh.diffuse([0., 0.6, 0.8]).into_iter().zip([2., 1., 0.5]) {
        assert!((value - expected).abs() < 1e-5);
    }
    let mut beam = FSHVectorRGB3::default();
    beam.add_diffuse([1., 0., 0.], white, 1.);
    assert!(beam.diffuse([1., 0., 0.])[0] > beam.diffuse([-1., 0., 0.])[0]);
    light.visible = false;
    assert_eq!(light.radiance(1., white), [0.; 3]);
}

/// Check the component basis, inherited flags, packed color and temperature response.
pub fn component() {
    let rotation = FQuat::from_rotator([-90., 12., 0.]);
    let field = |name: &str, kind: &str, data: &'static [u8]| FPropertyTag {
        name: name.into(),
        types: vec![kind.into()],
        flags: 0,
        index: 0,
        data,
    };
    let (mut sun, sky) = crate::sky::components();
    assert_eq!(sun.indirect_lighting_intensity, 0.5);
    assert!(sun.atmosphere_sun_light);
    assert_eq!(sun.atmosphere_sun_light_index, 0);
    assert_eq!(sun.source_angle, 0.5357);
    assert_eq!(sun.dynamic_shadow_cascades, 3);
    assert_eq!(sun.cascade_distribution_exponent, 2.);
    assert!(!sky.visible);
    check_atmosphere_setup(&sky);
    assert_eq!(sky.rayleigh[2], 0.5);
    assert!(sky.rayleigh[0] < sky.rayleigh[1]);
    assert!(
        ue_engine::sky_atmosphere::USkyAtmosphereComponent::from_fields(
            &[field("AtmosphereHeight", "FloatProperty", &[0; 4])],
            0
        )
        .is_err()
    );
    let Ok(fog) = ue_engine::height_fog::UExponentialHeightFogComponent::from_fields(&[], 3) else {
        panic!("Default fog rejected")
    };
    assert!((fog.density_at(5000.) - fog.density_at(0.) * 0.5).abs() < 1e-10);
    let mut layers = fog;
    layers.second_fog_data.fog_density = 0.04;
    layers.second_fog_data.fog_height_offset = -5000.;
    let scene = renderer::scene_core::FExponentialHeightFogSceneInfo::new(&layers, 100.);
    let uniforms =
        renderer::fog_rendering::FFogUniformParameters::init_fog_constants(&scene, 100., [0.; 3]);
    assert_eq!(uniforms.exponential_fog_parameters[2], 60636.);
    assert_eq!(uniforms.exponential_fog_parameters2[3], -4900.);
    assert!(
        (uniforms.exponential_fog_parameters2[0] - uniforms.exponential_fog_parameters[0]).abs()
            < 1e-10
    );
    assert_eq!(uniforms.exponential_fog_parameters3[3], f32::MAX);
    layers.volumetric = true;
    layers.volume_start = 300.;
    layers.distance = 2000.;
    layers.emissive = [100., 0., 0.];
    let quality = ue_engine::scalability::FVolumetricFogSettings::default();
    let Some(volume) =
        renderer::volumetric_fog::volume_parameters(&layers, [1307, 706], 10., quality)
    else {
        panic!("Enabled height fog failed to allocate a volume")
    };
    assert_eq!(volume.grid, [164, 89, 128]);
    assert_eq!(volume.distance, 2300.);
    assert_eq!(volume.start_distance, 300.);
    assert_eq!(volume.uv_max, [1307. / 1312., 707. / 712.]);
    assert!((volume.emissive[0] - 0.01).abs() < 1e-7);
    let Some([b, o, s]) = renderer::volumetric_fog::grid_z(10., 6000., 128, 32.) else {
        panic!("Invalid fog grid")
    };
    assert!(((19.5 * b + o).log2() * s).abs() < 1e-4);
    assert!(((6000. * b + o).log2() * s - 128.).abs() < 1e-4);
    assert!(!sun.cast_shadows);
    assert!((sun.direction[2] - 1.).abs() < 1e-6);
    let [r, g, b] = sun.irradiance();
    assert_eq!([r, b], [6., 0.]);
    assert!((g - 1.29516).abs() < 0.001);
    sun.use_temperature = true;
    sun.temperature = 2000.;
    assert!(sun.irradiance()[0] > r);
    sun.visible = false;
    assert_eq!(sun.irradiance(), [0.; 3]);
    let [r, g, b, _] = FLinearColor::from_temperature(6500.).0;
    assert!((r - 1.043).abs() < 0.01 && (g - 0.984).abs() < 0.01 && (b - 1.035).abs() < 0.01);
    let bad = field("Intensity", "FloatProperty", &[0, 0, 128, 127]);
    assert!(UDirectionalLightComponent::from_fields(&[bad], 0, rotation).is_err());
}

/// Require all temporal producers and reject page churn even with constant scene color.
fn check_temporal_preflight() -> Result<(), String> {
    use render_core::dump_gpu::{FCaptureStability, FTemporalHistorySample};
    let mut check = FCaptureStability::parse("2,1,2,0.5,0.01")
        .map_err(|e| format!("Configure history window: {e}"))?;
    let mut sample = FTemporalHistorySample::default();
    assert!(check.observe_history(sample.clone()).is_err());
    let packed = (0x3c0u32 | (0x3c0 << 11) | (0x1e0 << 22)).to_le_bytes();
    let mut eye = [0u8; 52];
    eye[40..52].copy_from_slice(&1f32.to_le_bytes().repeat(3));
    let color = 0x3c00u16.to_le_bytes().repeat(16);
    let records: [(&str, &str, &[u8]); 7] = [
        ("Lumen.SceneIndirectLighting", "PF_FloatR11G11B10", &packed),
        (
            "Lumen.RadianceCache.FinalRadianceAtlas",
            "PF_FloatR11G11B10",
            &packed,
        ),
        ("Lumen.Radiosity.NumFramesAccumulatedAtlas", "PF_G8", &[8]),
        ("GatherHistory", "GatherHistory", &color),
        ("ReflectionTemporal", "ReflectionHistory", &color[..24]),
        ("EyeAdaptationBuffer", "EyeHistory", &eye),
        ("SceneColor", "PF_FloatRGBA", &color[..8]),
    ];
    for (name, format, data) in records {
        sample
            .record(name, format, [1, 1], data)
            .map_err(|e| format!("Record test {name}: {e}"))?;
    }
    let frame = [0u8; 4];
    sample
        .record_pages(&[1; 8])
        .map_err(|e| format!("Initialize mapping: {e}"))?;
    assert_eq!(sample.means().next().map(|v| v.1), Some([1.; 4]));
    assert_eq!(check.observe_history(sample.clone()), Ok([0.; 2]));
    assert!(check.observe(&frame, [1, 1], [0, 0, 1, 1]).is_ok());
    let mut changed = sample.clone();
    changed
        .record_pages(&[2; 8])
        .map_err(|e| format!("Replace mapping: {e}"))?;
    assert!(check.observe_history(changed).is_err());
    assert_eq!(check.observe_history(sample), Ok([0.; 2]));
    assert!(check.observe(&frame, [1, 1], [0, 0, 1, 1]).is_ok());
    assert!(check.ready());
    Ok(())
}

/// Verify GPU frame decoding across native packed data and uncompressed D3D12 targets.
pub fn dump_gpu() {
    if let Err(error) = check_temporal_preflight() {
        panic!("{error}")
    }
    use render_core::dump_gpu::{FCaptureClock, FCaptureStability, pixel};
    let Ok(mut stability) = FCaptureStability::parse("3,1,2,0.75") else {
        panic!("Invalid presentation limits")
    };
    assert_eq!(stability.first_frame(7), Ok(4));
    let mut frame = [0u8; 12];
    for i in 0..3 {
        frame[0] = i * 100;
        frame[6] = i % 2;
        frame[7] = i * 100;
        assert!(stability.observe(&frame, [3, 1], [1, 0, 2, 1]).is_ok());
    }
    assert!(stability.ready());
    frame[6] = 2;
    assert!(stability.observe(&frame, [3, 1], [1, 0, 2, 1]).is_err());
    let Ok(layout) = render_core::hzb::FHZBLayout::new([1307, 706]) else {
        panic!("Cannot plan an odd-sized depth hierarchy")
    };
    assert_eq!(layout.extent(0), [1024, 512]);
    assert_eq!(layout.extent(layout.levels() - 1), [2, 1]);
    assert_eq!(
        layout.batches().collect::<Vec<_>>(),
        [(0, [128, 64]), (4, [8, 4]), (8, [1, 1])]
    );
    assert_eq!(layout.bytes(), 699050 * 8);
    assert_eq!(pixel("PF_R8G8", &[0, 255]), Some([0., 1., 0., 1.]));
    let Ok(clock) = FCaptureClock::from_history(
        br#"[{"DeltaWorldTime":0},{"DeltaWorldTime":0.125},{"DeltaWorldTime":0.25}]"#,
    ) else {
        panic!("Valid GPU capture history rejected");
    };
    assert_eq!(clock.frame_count(), Some(3));
    assert_eq!(clock.time(2), Ok(0.375));
    assert!(clock.time(3).is_err());
    assert!(FCaptureClock::from_history(br#"[{"DeltaWorldTime":0.1}]"#).is_err());
    assert!(FCaptureClock::parse("0.125,NaN").is_err());
    let Ok(layout) = rhi::FRHIReflectionTraceLayout::new([33, 31], true) else {
        panic!("Valid half-resolution trace grid rejected");
    };
    assert_eq!(layout.extent, [17, 16]);
    assert_eq!(layout.groups, [2, 1]);
    assert_eq!(layout.bytes, (17 * 16 * 3 + 2 * 257) * 8);
    assert!(rhi::FRHIReflectionTraceLayout::new([u32::MAX; 2], false).is_err());
    let checker = rhi::FRHIReflectionTraceLayout::with_factor([33, 31], [2, 1]);
    assert_eq!(checker.map(|layout| layout.extent), Ok([17, 31]));
    assert!(rhi::FRHIReflectionTraceLayout::with_factor([33, 31], [1, 2]).is_err());
    assert_eq!(pixel("PF_R16_UINT", &[0x42, 0x10]), Some([4162.; 4]));
    let packed = 1023u32 | (1023 << 20) | (3 << 30);
    assert_eq!(
        pixel("PF_A2B10G10R10", &packed.to_le_bytes()),
        Some([1., 0., 1., 1.])
    );
    assert_eq!(
        pixel("PF_B8G8R8A8", &[255, 0, 255, 255]),
        Some([1., 0., 1., 1.])
    );
    let values = [0., 1. / 1048576., 64512.];
    assert_eq!(render_core::FFloat3Packed::new(values).rgb(), values);
    let white = (15u32 << 6) | (15 << 17) | (15 << 27);
    assert_eq!(
        pixel("PF_FloatR11G11B10", &white.to_le_bytes()),
        Some([1.; 4])
    );
    assert_eq!(
        pixel("PF_FloatRGBA", &[0, 60, 0, 56, 0, 0, 0, 60]),
        Some([1., 0.5, 0., 1.])
    );
    assert_eq!(pixel("PF_FloatRGBA", &[0; 7]), None);
    assert_eq!(
        pixel("PF_G16R16", &[255, 255, 0, 0]),
        Some([1., 0., 0., 1.])
    );
    assert!(ue_core::thumbnail::FObjectThumbnail::supports_extent(
        128, 8192
    ));
    assert!(!ue_core::thumbnail::FObjectThumbnail::supports_extent(
        8192, 8192
    ));
    let bytes = [2f32, 4., 0.09, 2., 1., 0., 0., 0.].map(f32::to_le_bytes);
    let Ok(meter) = render_core::dump_gpu::FEyeAdaptationBuffer::read(bytes.as_flattened()) else {
        panic!("Invalid metering record")
    };
    assert_eq!(
        (meter.exposure, meter.target, meter.luminance),
        (2., 4., 0.09)
    );
    assert_eq!(meter.compensation * 0.18 / meter.target, meter.luminance);
}

/// Exercise reversed-Z camera clipping and fractional primary projection together.
pub fn primary_camera() -> Result<(), String> {
    use ue_engine::FSceneView;
    let config = ue_core::config::FConfigFile::parse(b"[/Script/Engine.Engine]\nNearClipPlane=5\n")
        .map_err(|e| format!("Read camera settings: {e}"))?;
    let mut view = FSceneView::orbit(ue_core::FIntRect::new(12, 8, 412, 208), 0., 0., 1.);
    view.near_clip_plane = FSceneView::configured_near_clip(Some(&config))
        .map_err(|e| format!("Resolve camera plane: {e}"))?;
    view.origin = [0.; 3];
    check_camera_cut(&view);
    view.resolution_fraction = Some(0.75);
    assert!(view.project([0., 4., 0.]).is_none());
    assert!(view.project([0., 5., 0.]).is_some());
    let raster = view.primary_projection().ok_or("Missing scaled camera")?;
    assert_eq!(raster.primary_extent(), [300, 150]);
    assert_eq!(raster.rect.min, view.rect.min);
    assert_eq!(raster.focal, view.focal * 0.75);
    assert_eq!(view.rect.width(), 400);
    assert!(raster.primary_projection().is_none());

    view.center = [212., 108.];
    view.focal = 200.;
    view.set_display_rect(ue_core::FIntRect::new(17, 12, 618, 312));
    assert_eq!(view.center, [317.5, 162.]);
    assert_eq!(view.focal, 300.5);
    let raster = view
        .primary_projection()
        .ok_or("Missing asymmetric camera")?;
    assert_eq!(raster.primary_extent(), [451, 225]);
    assert_eq!(raster.center, [242.5, 124.5]);
    assert!((raster.focal - 225.5).abs() < 0.0001);
    assert!((raster.focal_y() - 225.375).abs() < 0.0001);
    view.set_horizontal_fov(90., 1.);
    let primary = view
        .primary_projection()
        .ok_or("Missing perspective camera")?;
    assert_eq!(view.projection_scale(), primary.projection_scale());
    assert_eq!(primary.center, [242.5, 124.5]);
    assert_eq!(view.rect.width(), 601);
    Ok(())
}

/// Verify rectangular emitter settings, legacy versioned brightness and IES intensity overrides.
pub fn rect_and_ies() {
    use std::f32::consts::PI;
    use ue_core::transform::FTransform;
    use ue_engine::{
        local_light::{ELightUnits, ULocalLightComponent},
        rect_light::FRectLightSettings,
    };

    let mut rect = FRectLightSettings::default();
    assert_eq!((rect.source_width, rect.source_height), (64., 64.));
    assert_eq!((rect.barn_door_angle, rect.barn_door_length), (88., 20.));
    rect.source_width = 0.25;
    rect.source_height = 0.5;
    rect.barn_door_angle = 95.;
    rect.barn_door_length = 0.01;
    assert_eq!((rect.clamped_width(), rect.clamped_height()), (1., 1.));
    assert!((rect.barn_door_cos_angle() - 88f32.to_radians().cos()).abs() < 1e-6);
    assert_eq!(rect.effective_barn_door_length(), 0.1);
    let mut lines = 0usize;
    rect.wire(FTransform::identity(), 100., |_, _, _| lines += 1);
    assert!(lines > 4);

    let Ok(mut component) = ULocalLightComponent::from_fields_class(0, "RectLightComponent", &[])
    else {
        panic!("Missing default RectLight component")
    };
    component.intensity = 100.;
    component.units = ELightUnits::Candelas;
    assert!((component.compute_light_brightness() - 1_000_000.).abs() < 1.);
    component.units = ELightUnits::Lumens;
    assert!((component.compute_light_brightness() - 100. * (10_000. / PI)).abs() < 1.);
    component.units = ELightUnits::Nits;
    assert!((component.compute_light_brightness() - 100. * 64. * 64.).abs() < 1e-2);
    component.units = ELightUnits::EV;
    component.intensity = 3.;
    if let Some(area) = component.rect.as_mut() {
        area.broken_ev_math = true;
        area.legacy_doubling = true;
    }
    assert!((component.compute_light_brightness() - 2. * 3. * 80_000.).abs() < 1.);

    component.rect = None;
    component.units = ELightUnits::Candelas;
    component.intensity = 5.;
    component.ies_profile = Some("/Engine/EngineLightProfiles/NarrowComplex_IES".into());
    component.use_ies_brightness = true;
    component.ies_brightness = Some(12.);
    component.ies_brightness_scale = 0.5;
    component.ies_multiplier = 2.;
    assert!((component.compute_light_brightness() - 12. * 10_000.).abs() < 1.);
}

/// Exercise mounted engine LTC half-float lookup tables and IES light profile assets.
pub fn rect_and_ies_assets() -> Result<(), String> {
    let Some(root) = std::env::var_os("UE_ENGINE_DIR").map(std::path::PathBuf::from) else {
        return Ok(());
    };
    let mat = ue_engine::default_textures::FDefaultTextures::ggx_ltc_mat(&root)?
        .ok_or("Missing GGX_LTCMat asset")?;
    let amp = ue_engine::default_textures::FDefaultTextures::ggx_ltc_amp(&root)?
        .ok_or("Missing GGX_LTCAmp asset")?;
    assert_eq!((mat.width, mat.height), (64, 64));
    assert_eq!((amp.width, amp.height), (64, 64));
    assert!(
        mat.texels
            .iter()
            .flatten()
            .any(|&b| (b & 0x8000) != 0 || (b & 0x7fff) > 0x3c00)
    );
    for name in ["NarrowComplex_IES.uasset", "180Degree_IES.uasset"] {
        let bytes = std::fs::read(root.join("Content/EngineLightProfiles").join(name))
            .map_err(|e| format!("Read {name}: {e}"))?;
        let profile = ue_engine::texture_light_profile::UTextureLightProfile::read(&bytes)
            .map_err(|e| format!("Parse {name}: {e}"))?;
        assert_eq!((profile.data.width, profile.data.height), (256, 1));
        assert!(profile.texture_multiplier > 0.);
        assert!(
            profile
                .data
                .texels
                .iter()
                .flatten()
                .all(|&b| (b & 0x7c00) != 0x7c00)
        );
    }
    Ok(())
}
