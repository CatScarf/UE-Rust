use ue_engine::{
    UWorld, blueprint_generated_class::FLevelScriptBindings, game_mode_base::AGameModeBase,
};

pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_Mouse_Interaction";

/// Route native pointer hits into the placed sphere's compiled drag graph.
pub fn run(content: &std::path::Path, world: &mut UWorld) -> Result<(), String> {
    let ini = ue_core::config::FConfigFile::read(&content.join("../Config/DefaultEngine.ini"))
        .map_err(|e| format!("Mouse config: {e}"))?;
    let game =
        AGameModeBase::for_world(content, &ini, world).map_err(|e| format!("Mouse game: {e}"))?;
    let controllers = game
        .player_controller_class
        .hierarchy(content)
        .map_err(|e| format!("Mouse controller: {e}"))?;
    let map = std::fs::read(content.join("Maps/Blueprint/Blueprint_Mouse_Interaction.umap"))
        .map_err(|e| format!("Map: {e}"))?;
    let partition = world.partition.as_ref().ok_or("Missing mouse partition")?;
    let initial = partition.local_lights.clone();
    let mut lights = initial.clone();
    let links = FLevelScriptBindings::for_interaction(content, &map, partition)
        .map_err(|e| format!("Mouse bindings: {e}"))?;
    let mut level = links
        .instantiate(&mut lights)
        .map_err(|e| format!("Mouse runtime: {e}"))?;
    level
        .bind_pointer(&controllers)
        .map_err(|e| format!("Mouse settings: {e}"))?;
    level
        .begin_play()
        .map_err(|e| format!("Mouse BeginPlay: {e}"))?;
    let pose = level.target_view().ok_or("Missing mouse camera")?;
    let point = level
        .component_transform(135)
        .ok_or("Missing sphere")?
        .translation;
    eprintln!(
        "Mouse camera {:?} {:?} sphere {point:?} cursor {}",
        pose.cam_position,
        pose.cam_rotation,
        level.show_cursor()
    );
    let origin = pose.cam_position.map(f64::from);
    let ray = |x: f64| {
        Some((
            origin,
            std::array::from_fn(|i| {
                origin[i] + (point[i] + if i == 0 { x } else { 0. } - origin[i]) * 5.
            }),
        ))
    };
    level
        .update_pointer(world, ray(0.))
        .map_err(|e| format!("Hover: {e}"))?;
    eprintln!(
        "Mouse hit {:?}",
        level
            .pointer_hit()
            .map(|h| (h.actor, h.component, h.result.location))
    );
    if level.current_cursor() != 9 {
        return Err(format!("Missing hand cursor {}", level.current_cursor()));
    }
    if !level
        .pointer_button("LeftMouseButton", true)
        .map_err(|e| format!("Click: {e}"))?
    {
        return Err("No clicked primitive".into());
    }
    level
        .update_pointer(world, ray(15.))
        .map_err(|e| format!("Drag: {e}"))?;
    level.tick(0.016).map_err(|e| format!("Drag frame: {e}"))?;
    let moved = level
        .component_transform(135)
        .ok_or("Lost sphere")?
        .translation;
    eprintln!("Mouse moved {point:?} -> {moved:?}");
    if moved == point || (moved[2] - point[2]).abs() > 1e-4 {
        return Err("Invalid horizontal drag".into());
    }
    level
        .publish(world)
        .map_err(|e| format!("Dragged mesh: {e}"))?;
    if !level
        .pointer_button("LeftMouseButton", false)
        .map_err(|e| format!("Release: {e}"))?
    {
        return Err("No release hit".into());
    }
    level
        .update_pointer(world, None)
        .map_err(|e| format!("Leave: {e}"))?;
    level
        .tick(0.016)
        .map_err(|e| format!("Released frame: {e}"))?;
    if level.current_cursor() == 9
        || level
            .component_transform(135)
            .is_none_or(|p| p.translation != moved)
    {
        return Err("Drag still active after release".into());
    }
    let cube = level
        .component_transform(134)
        .ok_or("Missing sequenced cube")?
        .translation;
    let target = |point: [f64; 3]| {
        Some((
            origin,
            std::array::from_fn(|i| origin[i] + 5. * (point[i] - origin[i])),
        ))
    };
    level
        .update_pointer(world, target(cube))
        .map_err(|e| format!("Cube hover: {e}"))?;
    eprintln!(
        "Mouse cube {cube:?} hit {:?}",
        level.pointer_hit().map(|h| (h.actor, h.component))
    );
    // The authored FlipFlop sends Pause on the first click, then PlayLooping.
    for pressed in [true, false, true, false] {
        level
            .pointer_button("LeftMouseButton", pressed)
            .map_err(|e| format!("Cube click: {e}"))?;
    }
    for _ in 0..20 {
        level
            .tick(0.05)
            .map_err(|e| format!("Sequence frame: {e}"))?
    }
    let next = level
        .component_transform(134)
        .ok_or("Missing animated cube")?
        .translation;
    eprintln!("Mouse sequence {cube:?} -> {next:?}");
    if (next[0] - cube[0]).abs() < 1. || (next[2] - cube[2]).abs() > 1e-3 {
        return Err("Stationary sequence".into());
    }
    level
        .publish(world)
        .map_err(|e| format!("Publish sequence: {e}"))?;
    level
        .update_pointer(world, target(next))
        .map_err(|e| format!("Moving hover: {e}"))?;
    level
        .pointer_button("LeftMouseButton", true)
        .map_err(|e| format!("Pause click: {e}"))?;
    level.tick(0.05).map_err(|e| format!("Paused frame: {e}"))?;
    if level
        .component_transform(134)
        .is_none_or(|p| p.translation != next)
    {
        return Err("Sequence did not pause".into());
    }
    for down in [false, true, false] {
        level
            .pointer_button("LeftMouseButton", down)
            .map_err(|e| format!("Resume: {e}"))?;
    }
    for _ in 0..180 {
        level
            .tick(0.05)
            .map_err(|e| format!("Loop sequence: {e}"))?
    }
    let wrapped = level
        .component_transform(134)
        .ok_or("Lost looping cube")?
        .translation;
    if (wrapped[0] - cube[0]).abs() > 0.01 {
        return Err(format!("Unexpected loop boundary {wrapped:?}"));
    }
    level
        .reset_components(&initial)
        .map_err(|e| format!("Mouse end: {e}"))?;
    level
        .publish(world)
        .map_err(|e| format!("Mouse restore: {e}"))?;
    if level
        .component_transform(134)
        .is_none_or(|p| p.translation != cube)
    {
        return Err("Cube not restored".into());
    }
    drop(level);
    let mut assets = ue_launch::FPlayerAssets::load(content, &game, world)
        .map_err(|e| format!("Mouse player: {e}"))?;
    let mut player = assets
        .bind()
        .map_err(|e| format!("Possess mouse player: {e}"))?;
    let camera = player
        .tick_delta(world, 0.016)
        .map_err(|e| format!("First player frame: {e}"))?;
    let mut view =
        ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, 1280, 720), 0., 0., 1.);
    player.configure_view(&mut view, camera);
    player.set_view(&view);
    player.pointer(
        view.project(point.map(|v| v as f32))
            .ok_or("Sphere outside player camera")?,
    );
    player.keyboard(1, true);
    player
        .tick_delta(world, 0.016)
        .map_err(|e| format!("Player click: {e}"))?;
    if !player.hand_cursor()
        || player.controller_state().cursor_hit.is_none()
        || player.movement_state().2 != 1
    {
        return Err("Missed projected sphere".into());
    }
    player
        .publish(world)
        .map_err(|e| format!("Publish projected drag: {e}"))?;
    player.keyboard(1, false);
    player
        .tick_delta(world, 0.016)
        .map_err(|e| format!("Release projected drag: {e}"))?;
    player
        .restore(world)
        .map_err(|e| format!("Restore projected drag: {e}"))?;
    Ok(())
}
