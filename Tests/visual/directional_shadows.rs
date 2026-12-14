use renderer::{FRenderTimings, FSceneRenderer};
use ue_engine::{FSceneView, UWorld, directional_light::UDirectionalLightComponent};

/// Capture a receiver and require the actual shadow face count reported by D3D12.
fn sample(
    renderer: &mut FSceneRenderer,
    world: &UWorld,
    view: &FSceneView,
    expected: usize,
) -> Result<u8, String> {
    let mut timing = FRenderTimings::default();
    let frame = renderer
        .render_timed(
            std::slice::from_ref(view),
            world,
            (64, 64),
            &[0; 64 * 64 * 4],
            true,
            &mut timing,
        )
        .map_err(|e| format!("Render cascade sample: {e}"))?
        .ok_or("Missing cascade readback")?;
    let gpu = renderer
        .backend
        .gpu_timings()
        .ok_or("Missing shadow profile")?;
    if !timing.deferred || gpu.shadow_faces != expected || timing.shadow_faces != expected {
        return Err(format!("Expected {expected} cascades, got {gpu:?}"));
    }
    Ok(frame[(32 * 64 + 32) * 4 + 2])
}

/// Validate overlapping cascades with an off-camera caster, a mask and a disabled light.
pub(super) fn run(renderer: &mut FSceneRenderer, camera: &FSceneView) -> Result<(), String> {
    let mut world = super::scene().map_err(|e| format!("Build cascade scene: {e}"))?;
    let mut view = camera.clone();
    view.mode = ue_engine::EViewModeIndex::Lit;
    view.origin = [0., -200., 0.];
    view.post_process.lumen_gi = false;
    view.post_process.vignette_intensity = 0.;
    view.post_process.auto_exposure_bias = 0.;
    let mut sun = UDirectionalLightComponent::from_fields(
        &[],
        0,
        ue_core::transform::FQuat::from_rotator([0.; 3]),
    )
    .map_err(|e| format!("Create sun: {e}"))?;
    let axis = std::f32::consts::FRAC_1_SQRT_2;
    sun.direction = [axis, -axis, 0.];
    sun.intensity = 4.;
    sun.movable = true;
    sun.dynamic_shadow_distance_movable_light = 800.;
    sun.dynamic_shadow_cascades = 4;
    sun.cascade_distribution_exponent = 1.;
    let mut partition = ue_engine::partition::UWorldPartition::default();
    partition.lights.push(sun);
    world.partition = Some(partition);
    let open = sample(renderer, &world, &view, 4).map_err(|e| format!("Sun baseline: {e}"))?;
    super::local_lights::move_caster(&mut world, 50.)
        .map_err(|e| format!("Position directional blocker: {e}"))?;
    let mut shadowed = Vec::new();
    for depth in [180., 205., 215., 260., 430.] {
        view.origin[1] = -depth;
        shadowed
            .push(sample(renderer, &world, &view, 4).map_err(|e| format!("Depth {depth}: {e}"))?);
    }
    view.origin[1] = -200.;
    super::local_lights::set_mask(&mut world, 0).map_err(|e| format!("Punch shadow mask: {e}"))?;
    let cutout = sample(renderer, &world, &view, 4).map_err(|e| format!("Masked cascade: {e}"))?;
    super::local_lights::set_mask(&mut world, 255)
        .map_err(|e| format!("Restore shadow mask: {e}"))?;
    let scene = world.partition.as_mut().ok_or("Missing sun partition")?;
    scene.lights[0].cast_shadows = false;
    let disabled =
        sample(renderer, &world, &view, 0).map_err(|e| format!("Disable cascades: {e}"))?;
    eprintln!(
        "Cascade response open={open} split={shadowed:?} cutout={cutout} disabled={disabled}"
    );
    if open == 0 || cutout != open || disabled != open || shadowed.iter().any(|&v| v >= open) {
        return Err(format!("Incorrect cascade response at splits {shadowed:?}"));
    }
    Ok(())
}
