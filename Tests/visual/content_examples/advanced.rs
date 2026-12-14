use ue_engine::{
    UWorld,
    blueprint_generated_class::{FLevelScriptBindings, FLevelScriptRuntime},
};

pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_Advanced";

/// Exercise inherited gameplay events with the serialized level and component delegates.
pub fn run(content: &std::path::Path, world: &mut UWorld) -> Result<(), String> {
    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_Advanced.umap"))
        .map_err(|e| format!("Advanced map: {e}"))?;
    let partition = world
        .partition
        .as_ref()
        .ok_or("Missing Advanced partition")?;
    let initial = partition.local_lights.clone();
    let mut lights = initial.clone();
    let bindings = FLevelScriptBindings::for_interaction(content, &bytes, partition)
        .map_err(|e| format!("Link Advanced: {e}"))?;
    let mut level = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Advanced actors: {e}"))?;
    level
        .begin_play()
        .map_err(|e| format!("Start Advanced: {e}"))?;
    door(&mut level).map_err(|e| format!("Door: {e}"))?;
    spotlight(&mut level).map_err(|e| format!("Follow light: {e}"))?;
    for (index, actor) in (30..=32).enumerate() {
        pickup(world, &mut level, actor, 221 + index as i32)
            .map_err(|e| format!("Pickup {actor}: {e}"))?;
    }
    if !matches!(
        level.take_pawn_damage().as_slice(),
        [[core_uobject::frame::Value::Float(-30.), _, _, _]]
    ) {
        return Err("Missing health event".into());
    }
    level
        .reset_components(&initial)
        .map_err(|e| format!("End Advanced: {e}"))?;
    level
        .publish(world)
        .map_err(|e| format!("Restore Advanced: {e}"))?;
    if !(249..=251).all(|id| level.component_transform(id).is_some())
        || !level.screen_messages().is_empty()
    {
        return Err("Incomplete Advanced restoration".into());
    }
    Ok(())
}

/// Approach from both local sides and check opposite swing directions and end contacts.
fn door(level: &mut FLevelScriptRuntime<'_>) -> Result<(), String> {
    let shape = level
        .triggers()
        .iter()
        .find(|s| s.component == 15)
        .ok_or("No door trigger")?;
    let pose = shape.pose;
    let offset = shape.extent[0] * 0.5;
    let initial = level.component_transform(237).ok_or("No door mesh")?;
    let mut angles = Vec::new();
    for side in [-1., 1.] {
        let delta = pose.rotation.rotate([side * offset, 0., 0.]);
        let center = std::array::from_fn(|i| pose.translation[i] + delta[i]);
        level
            .update_overlaps(0, center, 32., 80.)
            .map_err(|e| format!("Enter door: {e}"))?;
        for _ in 0..41 {
            level.tick(0.05).map_err(|e| format!("Swing: {e}"))?
        }
        let angle = level
            .component_transform(237)
            .ok_or("Lost panel")?
            .relative_to(initial)
            .rotation
            .rotator()[1];
        angles.push(angle);
        let outside = pose.rotation.rotate([side * (offset * 2. + 64.), 0., 0.]);
        level
            .update_overlaps(
                0,
                std::array::from_fn(|i| pose.translation[i] + outside[i]),
                32.,
                80.,
            )
            .map_err(|e| format!("Leave door: {e}"))?;
        for _ in 0..41 {
            level.tick(0.05).map_err(|e| format!("Close: {e}"))?
        }
        let closed = level
            .component_transform(237)
            .ok_or("Lost door")?
            .relative_to(initial)
            .rotation
            .rotator()[1];
        if closed.abs() > 0.1 {
            return Err(format!("Door stayed open {closed}"));
        }
    }
    eprintln!("Advanced door {angles:?}");
    if angles[0] * angles[1] >= 0. || angles.iter().any(|angle| (angle.abs() - 90.).abs() > 0.1) {
        return Err("Missing opposite door swings".into());
    }
    Ok(())
}

/// Move the pawn through the detection distance and observe the authored hinge animation.
fn spotlight(level: &mut FLevelScriptRuntime<'_>) -> Result<(), String> {
    let start = level.component_transform(289).ok_or("Missing lamp")?;
    let base = level
        .component_transform(286)
        .ok_or("Missing spotlight base")?;
    for (range, inside) in [(200., true), (4000., false)] {
        let mut center = base.translation;
        center[1] += range;
        level
            .update_overlaps(0, center, 32., 80.)
            .map_err(|e| format!("Move to lamp: {e}"))?;
        for i in 0..12 {
            level
                .tick(0.05)
                .map_err(|e| format!("Lamp frame {i}: {e}"))?
        }
        let detected = level.actor_property(37, "Player in range");
        if detected != Some(&core_uobject::frame::Value::Bool(inside)) {
            return Err(format!("Spotlight range {range}: {detected:?}"));
        }
        if inside
            && level
                .component_transform(289)
                .is_none_or(|pose| pose.rotation == start.rotation)
        {
            return Err("Stationary lamp".into());
        }
    }
    Ok(())
}

/// Collect an item through the pawn capsule and check trigger removal and final scene registration.
fn pickup(
    world: &mut UWorld,
    level: &mut FLevelScriptRuntime<'_>,
    actor: i32,
    trigger: i32,
) -> Result<(), String> {
    let slot = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .and_then(|l| l.actor_exports.iter().position(|id| *id == actor))
        .ok_or("Missing pickup owner")?;
    let center = level
        .triggers()
        .iter()
        .find(|s| s.component == trigger)
        .ok_or("Missing pickup trigger")?
        .pose
        .translation;
    let previous = level.screen_messages().len();
    level
        .update_overlaps(0, center, 32., 80.)
        .map_err(|e| format!("Pickup contact: {e}"))?;
    if level.component_alive(actor, trigger) {
        return Err("Trigger still registered".into());
    }
    for i in 0..30 {
        level
            .update_overlaps(0, center, 32., 80.)
            .map_err(|e| format!("Repeat pickup: {e}"))?;
        level
            .tick(0.05)
            .map_err(|e| format!("Pickup frame {i}: {e}"))?;
        level
            .publish(world)
            .map_err(|e| format!("Pickup publication {i}: {e}"))?;
        if !level.actor_alive(actor) {
            break;
        }
    }
    if level.screen_messages().len() != previous + 1 {
        return Err(format!("Expected one new pickup message for {actor}"));
    }
    let text = &level
        .screen_messages()
        .last()
        .ok_or("Missing pickup message")?
        .text;
    if world
        .geometry
        .as_ref()
        .and_then(|g| g.components[slot].as_ref())
        .is_some()
        || world.actors[slot].visible
    {
        return Err("Pickup still registered in scene".into());
    }
    if level.actor_alive(actor) || text.is_empty() {
        return Err(format!("Unfinished pickup {actor}"));
    }
    eprintln!("Advanced pickup {actor}: {text}");
    Ok(())
}
