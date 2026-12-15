use ue_core::transform::{FQuat, FTransform};
use ue_engine::{FSceneView, UWorld, local_light::ULocalLightComponent};

/// Render an isolated light with the same scene descriptors used by the editor.
fn sample(
    renderer: &mut renderer::FSceneRenderer,
    view: &FSceneView,
    world: &UWorld,
) -> Result<[u8; 3], String> {
    let mut timing = renderer::FRenderTimings::default();
    let frame = renderer
        .render_timed(
            std::slice::from_ref(view),
            world,
            (64, 64),
            &[0; 64 * 64 * 4],
            true,
            &mut timing,
        )
        .map_err(|e| format!("Render light sample: {e}"))?
        .ok_or("Missing light readback")?;
    if !timing.deferred || timing.local_lights != 1 {
        return Err(format!(
            "Unexpected local light count {}",
            timing.local_lights
        ));
    }
    let expected = world
        .partition
        .as_ref()
        .ok_or("No local lighting")?
        .local_lights
        .iter()
        .filter(|light| light.cast_shadows && light.shadow_resolution_scale > 0.)
        .map(|light| {
            if light.cone_angles.is_some() {
                1usize
            } else {
                6
            }
        })
        .sum::<usize>();
    if timing.shadow_faces != expected {
        return Err(format!(
            "Expected {expected} projected faces, got {}",
            timing.shadow_faces
        ));
    }
    let offset = (32 * 64 + 32) * 4;
    Ok([frame[offset + 2], frame[offset + 1], frame[offset]])
}

/// Check positional falloff and cone rejection independently of sky and GI.
pub(super) fn run(
    renderer: &mut renderer::FSceneRenderer,
    camera: &FSceneView,
) -> Result<(), String> {
    let mut view = camera.clone();
    view.mode = ue_engine::EViewModeIndex::Lit;
    view.post_process.lumen_gi = false;
    view.post_process.vignette_intensity = 0.;
    view.post_process.auto_exposure_bias = 0.;
    let mut world = super::scene().map_err(|e| format!("Light receiver: {e}"))?;
    let mut light = ULocalLightComponent::from_fields(0, false, &[])
        .map_err(|e| format!("Test local light: {e}"))?;
    light.intensity = 2500.;
    light.attenuation_radius = 300.;
    light.color = [1., 0., 0.];
    let mut partition = ue_engine::partition::UWorldPartition::default();
    partition.local_lights.push(light);
    partition.transforms.push(FTransform {
        translation: [0., -100., 0.],
        ..FTransform::identity()
    });
    world.partition = Some(partition);
    let mut metered = view.clone();
    let defaults = ue_engine::FPostProcessSettings::default();
    metered.post_process.auto_exposure_min_brightness = defaults.auto_exposure_min_brightness;
    metered.post_process.auto_exposure_max_brightness = defaults.auto_exposure_max_brightness;
    let adapted =
        sample(renderer, &metered, &world).map_err(|e| format!("Meter local light: {e}"))?;
    let mut samples = Vec::new();
    for (distance, cone, yaw) in [
        (100., false, 0.),
        (200., false, 0.),
        (350., false, 0.),
        (100., true, 90.),
        (100., true, -90.),
    ] {
        let scene = world.partition.as_mut().ok_or("Missing light test scene")?;
        scene.transforms[0].translation[1] = -distance;
        scene.transforms[0].rotation = FQuat::from_rotator([0., yaw, 0.]);
        scene.local_lights[0].cone_angles = cone.then_some([10., 30.]);
        samples.push(
            sample(renderer, &view, &world)
                .map_err(|e| format!("Light at {distance} yaw {yaw}: {e}"))?,
        );
    }
    eprintln!("Local light response {samples:?} metered={adapted:?}");
    if adapted == samples[0] {
        return Err("Automatic exposure did not change the light meter response".into());
    }
    if samples[0][0] <= samples[1][0]
        || samples[1][0] <= samples[2][0]
        || samples[0][0] <= samples[0][2]
        || samples[3] != samples[0]
        || samples[4] != samples[2]
    {
        return Err(format!("Point and spot response: {samples:?}"));
    }

    let scene = world.partition.as_mut().ok_or("No local shadow scene")?;
    scene.transforms[0].translation = [100., -100., 0.];
    scene.local_lights[0].cone_angles = None;
    let unobstructed =
        sample(renderer, &view, &world).map_err(|e| format!("Unobstructed light: {e}"))?;
    let mut occlusion = Vec::new();
    for (distance, shadow) in [(150., true), (50., true), (50., false)] {
        move_caster(&mut world, distance).map_err(|e| format!("Move light blocker: {e}"))?;
        world
            .partition
            .as_mut()
            .ok_or("No shadow light")?
            .local_lights[0]
            .cast_shadows = shadow;
        occlusion.push(
            sample(renderer, &view, &world).map_err(|e| format!("Blocker at {distance}: {e}"))?,
        );
    }
    if occlusion[0] != unobstructed
        || occlusion[1][0] >= unobstructed[0]
        || occlusion[2] != unobstructed
    {
        return Err(format!(
            "Finite shadow segment {unobstructed:?} versus {occlusion:?}"
        ));
    }
    spot_shadows(renderer, &view, &mut world).map_err(|e| format!("Spot light shadow: {e}"))?;
    Ok(())
}

/// Check depth reuse for a camera move and rejection after changing the caster mask.
fn spot_shadows(
    renderer: &mut renderer::FSceneRenderer,
    view: &FSceneView,
    world: &mut UWorld,
) -> Result<(), String> {
    let scene = world.partition.as_mut().ok_or("Missing spotlight scene")?;
    scene.transforms[0].rotation = FQuat::from_rotator([0., 135., 0.]);
    scene.local_lights[0].cast_shadows = true;
    scene.local_lights[0].cone_angles = Some([10., 30.]);
    let blocked = sample(renderer, view, world).map_err(|e| format!("Initial spot depth: {e}"))?;
    let cold = renderer
        .backend
        .gpu_timings()
        .ok_or("No cold shadow timer")?;
    if cold.shadow_faces != 1 || cold.cached_shadow_faces != 0 || cold.shadow_depth.is_zero() {
        return Err(format!("Missing spotlight rasterization {cold:?}"));
    }
    let mut moved = view.clone();
    moved.origin[0] += 0.25;
    let dark = sample(renderer, &moved, world).map_err(|e| format!("Move around spot: {e}"))?;
    let warm = renderer
        .backend
        .gpu_timings()
        .ok_or("No warm shadow timer")?;
    if warm.cached_shadow_faces != 1 || !warm.shadow_depth.is_zero() || warm.base_pass.is_zero() {
        return Err(format!(
            "Camera movement invalidated local shadows {warm:?}"
        ));
    }
    let mut colors = Vec::new();
    for alpha in [0, 255] {
        set_mask(world, alpha).map_err(|e| format!("Caster alpha {alpha}: {e}"))?;
        let color =
            sample(renderer, &moved, world).map_err(|e| format!("Shadow clip {alpha}: {e}"))?;
        let gpu = renderer
            .backend
            .gpu_timings()
            .ok_or("Missing shadow cache timers")?;
        if gpu.cached_shadow_faces != 0 || gpu.shadow_depth.is_zero() {
            return Err(format!("Stale masked shadow {gpu:?}"));
        }
        colors.push(color);
    }
    eprintln!(
        "Shadow spot={blocked:?} camera={dark:?} mask={colors:?} depth={:?} cached={:?}",
        cold.shadow_depth, warm.shadow_depth
    );
    let scene = world.partition.as_mut().ok_or("No shadow settings")?;
    scene.local_lights[0].shadow_resolution_scale = 0.;
    let faded = sample(renderer, &moved, world).map_err(|e| format!("Fade shadow: {e}"))?;
    if faded != colors[0] {
        return Err(format!("Zero resolution retained a shadow {faded:?}"));
    }
    if colors[0][0] <= dark[0] || colors[1] != dark || blocked != dark {
        return Err(format!(
            "Invalid spotlight occlusion {blocked:?} {dark:?} {colors:?}"
        ));
    }
    Ok(())
}

/// Bind a native masked material to the off-camera shadow caster.
pub(super) fn set_mask(world: &mut UWorld, alpha: u8) -> Result<(), String> {
    use ue_engine::material_compiler::{EBlendMode, FMaterialProgram};
    let material = world
        .geometry
        .as_mut()
        .and_then(|g| g.components[1].as_mut())
        .and_then(|shape| shape.surface.as_mut())
        .ok_or("No caster surface")?
        .as_mut()
        .map_err(|e| format!("Caster material: {e}"))?;
    let mut program = FMaterialProgram {
        instructions: vec![[0., 1., 1., 1.], [12., 1., 1., 0.], [11., 1., 4., 0.]],
        opacity_output: Some(2),
        blend: EBlendMode::Masked { clip: 0.5 },
        ..Default::default()
    };
    program
        .append_texture(1, 1, &[[0, 0, 0, alpha]], false)
        .map_err(|e| format!("Shadow alpha texture: {e}"))?;
    material.program = Some(std::sync::Arc::new(program));
    Ok(())
}

/// Place the second triangle along a diagonal light ray outside the primary ray.
pub(super) fn move_caster(world: &mut UWorld, distance: f64) -> Result<(), String> {
    let caster = world
        .geometry
        .as_mut()
        .and_then(|g| g.components.get_mut(1))
        .and_then(Option::as_mut)
        .ok_or("Missing shadow caster")?;
    let transform = FTransform {
        translation: [distance, -distance - 25., 0.],
        scale: [0.25; 3],
        ..FTransform::identity()
    };
    caster
        .transform(FTransform::identity(), transform)
        .map_err(|e| format!("Transform caster: {e}"))?;
    world.actors[1].location = caster.center;
    world.actors[1].size = caster.size;
    Ok(())
}
