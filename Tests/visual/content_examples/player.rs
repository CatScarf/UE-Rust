use std::path::Path;
use ue_engine::{FLevelViewportInfo, UWorld, blueprint_generated_class::FLevelScriptBindings};

/// Exercise the original pawn, HUD, interaction interface and authored sprint bindings.
pub fn run(
    project: &Path,
    world: &mut UWorld,
    scripts: &FLevelScriptBindings,
) -> Result<(), String> {
    let [x, y, z] = scripts
        .spheres()
        .next()
        .ok_or("No interactive sphere")?
        .center;
    let pose = FLevelViewportInfo {
        cam_position: [x as f32 - 150., y as f32, z as f32 - 70.],
        cam_rotation: [0.; 3],
    };
    let mut assets = ue_launch::FPlayerAssets::from_project_at(project, world, Some(pose))
        .map_err(|e| format!("Player assets: {e}"))?;
    let mut player = assets.bind().map_err(|e| format!("Possess: {e}"))?;
    let view = player
        .tick_delta(world, 0.)
        .map_err(|e| format!("Begin play: {e}"))?;
    let text = player.widget_text("InteractionText");
    if text != Some("Press Button") {
        return Err(format!(
            "Interaction HUD {text:?} from {:?} to {x},{y},{z}",
            view.cam_position
        ));
    }
    super::widget::run(&player).map_err(|e| format!("Player canvas: {e}"))?;
    let lights = |world: &UWorld| {
        world
            .partition
            .iter()
            .flat_map(|p| p.local_lights.iter().map(|light| light.intensity))
            .collect::<Vec<_>>()
    };
    let original = lights(world);
    player.keyboard(1, true);
    player
        .tick_delta(world, 0.)
        .map_err(|e| format!("Interact: {e}"))?;
    {
        player.publish(world).map_err(|e| format!("Publish: {e}"))?;
        if !lights(world)
            .iter()
            .zip(&original)
            .any(|(&v, &old)| v != old && v == 40000.)
        {
            return Err("Player did not switch on the bulb".into());
        }
    }
    player.keyboard(1, false);
    player.keyboard(160, true);
    player
        .tick_delta(world, 0.)
        .map_err(|e| format!("Sprint: {e}"))?;
    let speed = player.movement_state().0.max_walk_speed;
    if speed != 2200. {
        return Err(format!("Unexpected sprint {speed}"));
    }
    player.keyboard(160, false);
    player.keyboard(87, true);
    player.mouse(8, 0);
    let next = player
        .tick_delta(world, 1. / 60.)
        .map_err(|e| format!("Move: {e}"))?;
    let (movement, _, callbacks) = player.movement_state();
    if movement.max_walk_speed != 600.
        || view.cam_rotation == next.cam_rotation
        || view.cam_position[0] == next.cam_position[0]
    {
        return Err(format!(
            "Movement speed={} position={:?} rotation={:?}",
            movement.max_walk_speed, next.cam_position, next.cam_rotation
        ));
    }
    {
        player
            .restore(world)
            .map_err(|e| format!("Return to editor: {e}"))?;
        if original != lights(world) {
            return Err("Player light leaked into editor".into());
        }
    }
    eprintln!(
        "Welcome Player HUD=Press Button sprint={speed} callbacks={callbacks} rotation={:?}",
        next.cam_rotation
    );
    Ok(())
}
