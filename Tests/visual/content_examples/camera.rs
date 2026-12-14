use std::path::Path;
use ue_core::FIntRect;
use ue_engine::{FSceneView, UWorld};
use ue_launch::{FLocalPlayer, FPlayerAssets};

/// Advance a real player frame and project through the current camera's animated lens.
fn frame(
    player: &mut FLocalPlayer<'_>,
    world: &UWorld,
    dt: f64,
    alpha: f32,
) -> Result<FSceneView, String> {
    let pose = player
        .tick_delta(world, dt)
        .map_err(|e| format!("Camera advance {dt}: {e}"))?;
    let mut view = FSceneView::orbit(FIntRect::new(0, 0, 1280, 720), 0., 0., 1.);
    view.post_process = world.post_process_settings(pose.cam_position, Default::default());
    let initial = view.post_process.vignette_intensity;
    player.configure_view(&mut view, pose);
    let settings = player.camera().ok_or("Missing player camera")?;
    let expected = 90. - 40. * alpha;
    let focal = 640. / (expected.to_radians() * 0.5).tan();
    let vignette = initial + (1.5 - initial) * alpha;
    if (view.focal - focal).abs() > 0.01
        || (view.post_process.vignette_intensity - vignette).abs() > 0.001
        || (settings.field_of_view - expected).abs() > 0.001
        || (settings.post_process_blend_weight - alpha).abs() > 0.001
    {
        return Err(format!(
            "Lens t={alpha}: fov={} weight={} focal={} vignette={}",
            settings.field_of_view,
            settings.post_process_blend_weight,
            view.focal,
            view.post_process.vignette_intensity
        ));
    }
    Ok(view)
}

/// Spawn at the map's selected start and evaluate both directions of the camera timeline.
pub fn run(project: &Path, world: &UWorld) -> Result<(), String> {
    let mut assets =
        FPlayerAssets::from_project(project, world).map_err(|e| format!("Map spawn: {e}"))?;
    let mut player = assets.bind().map_err(|e| format!("Player camera: {e}"))?;
    let initial = frame(&mut player, world, 0., 0.).map_err(|e| format!("Initial view: {e}"))?;
    let (movement, _, _) = player.movement_state();
    let shape = chaos::FCapsule {
        radius: movement.radius,
        half_height: movement.half_height,
    };
    if let Some(offset) = world.encroaching_blocking_geometry(shape, movement.position) {
        return Err(format!("Player start overlaps by {offset:?}"));
    }
    player.keyboard(2, true);
    let middle = frame(&mut player, world, 0.25, 0.5).map_err(|e| format!("Zoom in: {e}"))?;
    let zoomed = frame(&mut player, world, 0.25, 1.).map_err(|e| format!("Full zoom: {e}"))?;
    player.keyboard(2, false);
    frame(&mut player, world, 0.25, 0.5).map_err(|e| format!("Zoom out: {e}"))?;
    let restored =
        frame(&mut player, world, 0.25, 0.).map_err(|e| format!("Return to normal: {e}"))?;
    let (movement, character, _) = player.movement_state();
    if character.falling || movement.velocity[2] != 0. || restored.focal != initial.focal {
        return Err(format!(
            "Unstable player at {:?}, velocity {:?}",
            movement.position, movement.velocity
        ));
    }
    player.keyboard(160, true);
    player.keyboard(2, true);
    frame(&mut player, world, 0.25, 0.5).map_err(|e| format!("Refocus lens: {e}"))?;
    player.blur();
    frame(&mut player, world, 0.25, 0.).map_err(|e| format!("Focus release: {e}"))?;
    if player.movement_state().0.max_walk_speed != 600. {
        return Err("Stuck sprint after losing focus".into());
    }
    eprintln!(
        "Welcome Player camera origin={:?} grounded={:?} focal={:.1}/{:.1}/{:.1} vignette={}",
        initial.origin,
        restored.origin,
        initial.focal,
        middle.focal,
        zoomed.focal,
        zoomed.post_process.vignette_intensity
    );
    Ok(())
}
