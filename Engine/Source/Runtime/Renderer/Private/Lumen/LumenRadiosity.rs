use rhi::FRHIRadiosityParameters;

/// Select the Lumen card sampling lattice from the final blended view.
pub(super) fn parameters(
    view: &ue_engine::FSceneView,
    lighting: ue_engine::scalability::FLumenSceneLightingSettings,
) -> FRHIRadiosityParameters {
    let settings = &view.post_process;
    let quality = settings.lumen_scene_lighting_quality;
    let spacing = if quality >= 6. {
        lighting.probe_spacing / 2
    } else {
        lighting.probe_spacing
    };
    let resolution = (lighting.hemisphere_resolution as f32 * quality.clamp(0.5, 4.).sqrt()) as u32;
    FRHIRadiosityParameters {
        probe_spacing: spacing.clamp(1, 8).next_power_of_two(),
        enabled: lighting.radiosity,
        probe_occlusion_strength: lighting.probe_occlusion_strength(),
        capture_hit_distance: false,
        filter_kernel: lighting.filter_kernel(),
        temporal: lighting.temporal,
        max_frames: lighting.max_frames_accumulated,
        jitter_index: lighting.fixed_jitter_index,
        trace_bias: lighting.trace_bias(),
        max_ray_intensity: lighting.max_ray_intensity(),
        plane_depth_scale: lighting.plane_depth_scale(),
        hemisphere_resolution: resolution.clamp(1, 16),
        max_trace_distance: settings.lumen_max_trace_distance.clamp(0.01, 1_048_576.),
    }
}
