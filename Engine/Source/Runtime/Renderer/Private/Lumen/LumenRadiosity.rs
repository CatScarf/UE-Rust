use rhi::FRHIRadiosityParameters;

/// Select the Lumen card sampling lattice from the final blended view.
pub(super) fn parameters(view: &ue_engine::FSceneView) -> FRHIRadiosityParameters {
    let settings = &view.post_process;
    let quality = settings.lumen_scene_lighting_quality;
    let spacing = if quality >= 6. { 2 } else { 4 };
    let resolution = (4. * quality.clamp(0.5, 4.).sqrt()) as u32;
    FRHIRadiosityParameters {
        probe_spacing: spacing,
        hemisphere_resolution: resolution.clamp(1, 16),
        max_trace_distance: settings.lumen_max_trace_distance.clamp(0.01, 1_048_576.),
    }
}
