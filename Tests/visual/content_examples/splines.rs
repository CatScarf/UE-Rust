use ue_engine::UWorld;

pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_Splines";

/// Verify authored distance tables, world poses and all placed spline mesh sections.
pub fn run(content: &std::path::Path, world: &mut UWorld) -> Result<(), String> {
    let level = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .ok_or("Missing spline level")?;
    for (id, count, length) in [
        (229, 5, 417.09909),
        (230, 4, 273.26031),
        (231, 21, 726.23016),
        (232, 5, 330.63513),
    ] {
        let component = level
            .splines
            .get(&id)
            .ok_or_else(|| format!("Missing spline {id}: {:?}", level.component_errors))?;
        let curves = &component.curves;
        if curves.point_count() != count || (curves.length() - length).abs() > 0.001 {
            return Err(format!("Invalid spline {id} length {}", curves.length()));
        }
        let mut prev = None;
        for step in 0..=32 {
            let d = curves.length() * f64::from(step) / 32.;
            let pose = component
                .transform_at_distance(d, true)
                .map_err(|e| format!("Sample {id}: {e}"))?;
            if prev == Some(pose.translation) || !pose.translation.iter().all(|v| v.is_finite()) {
                return Err(format!("Invalid spline {id} step {step}"));
            }
            prev = Some(pose.translation);
        }
    }
    let geometry = world.geometry.as_ref().ok_or("Missing spline geometry")?;
    if !geometry.unresolved.is_empty() {
        return Err(format!(
            "Spline geometry {:?}",
            geometry
                .unresolved
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .take(8)
                .collect::<Vec<_>>()
        ));
    }
    for id in 233..=235 {
        let faces = geometry
            .components
            .iter()
            .flatten()
            .find_map(|mesh| mesh.component_faces(id))
            .ok_or_else(|| format!("No spline mesh {id}"))?;
        if faces.is_empty() || faces.iter().flatten().flatten().any(|v| !v.is_finite()) {
            return Err(format!("Invalid spline mesh {id}"));
        }
        eprintln!("Spline component={id} triangles={}", faces.len());
    }
    animate(content, world).map_err(|e| format!("Animated spline: {e}"))?;
    trace(content, world).map_err(|e| format!("Spline effects: {e}"))
}

/// Check the moving Cascade origin, fractional emission, ribbon history and light lifetime.
fn trace(content: &std::path::Path, world: &mut UWorld) -> Result<(), String> {
    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_Splines.umap"))
        .map_err(|e| format!("Read trail package: {e}"))?;
    let partition = world.partition.as_ref().ok_or("Missing trail world")?;
    let initial = partition.local_lights.clone();
    let mut lights = initial.clone();
    let bindings = ue_engine::blueprint_generated_class::FLevelScriptBindings::link(
        content, &bytes, partition, 38,
    )
    .map_err(|e| format!("Link trail: {e}"))?;
    let mut level = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Create trail: {e}"))?;
    level
        .begin_play()
        .map_err(|e| format!("Start trail: {e}"))?;
    for i in 0..16 {
        level
            .tick(1. / 64.)
            .map_err(|e| format!("Trail {i}: {e}"))?
    }
    level
        .publish(world)
        .map_err(|e| format!("Publish trail: {e}"))?;
    let trail = level
        .sprite_batches()
        .find(|b| b.ribbon)
        .ok_or("Missing ribbon")?;
    let lengths: Vec<_> = level.sprite_batches().map(|b| b.particles.len()).collect();
    if trail.particles.len() != 26
        || lengths.len() != 4
        || world.sprite_lights.len() != 1
        || trail.particles.first().map(|p| p.position) == trail.particles.last().map(|p| p.position)
    {
        return Err(format!(
            "Incorrect trail {lengths:?}, lights {}",
            world.sprite_lights.len()
        ));
    }
    eprintln!(
        "Spline Cascade particles={lengths:?} lights={}",
        world.sprite_lights.len()
    );
    level
        .reset_components(&initial)
        .map_err(|e| format!("End trail: {e}"))?;
    level
        .publish(world)
        .map_err(|e| format!("Clear trail: {e}"))?;
    if !world.sprite_lights.is_empty() {
        return Err("Stale particle lights".into());
    }
    Ok(())
}

/// Read an independent copy of the moving vine's triangle stream.
fn vine(world: &UWorld) -> Result<Vec<ue_engine::mesh::Triangle>, String> {
    world
        .geometry
        .as_ref()
        .and_then(|g| {
            g.components
                .iter()
                .flatten()
                .find_map(|m| m.component_faces(233))
        })
        .map(|v| v.to_vec())
        .ok_or_else(|| "No vine mesh".to_owned())
}

/// Execute the authored growth track and check that EndPlay restores the original pose.
fn animate(content: &std::path::Path, world: &mut UWorld) -> Result<(), String> {
    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_Splines.umap"))
        .map_err(|e| format!("Read spline package: {e}"))?;
    let partition = world.partition.as_ref().ok_or("Missing spline partition")?;
    let initial = partition.local_lights.clone();
    let mut lights = initial.clone();
    let bindings = ue_engine::blueprint_generated_class::FLevelScriptBindings::link(
        content, &bytes, partition, 39,
    )
    .map_err(|e| format!("Link vine: {e}"))?;
    let mut level = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Instantiate vine: {e}"))?;
    level.begin_play().map_err(|e| format!("Start vine: {e}"))?;
    let saved = vine(world).map_err(|e| format!("Saved geometry: {e}"))?;
    let mut previous = saved.clone();
    let mut changed = 0;
    for i in 1..=16 {
        level
            .tick(0.5)
            .map_err(|e| format!("Growth frame {i}: {e}"))?;
        level
            .publish(world)
            .map_err(|e| format!("Vine mesh {i}: {e}"))?;
        let next = vine(world).map_err(|e| format!("Read frame {i}: {e}"))?;
        if next != previous {
            changed += 1
        }
        previous = next;
    }
    if changed < 2 {
        return Err(format!(
            "No growth, value {:?}",
            level.actor_property(39, "Growth value")
        ));
    }
    level
        .reset_components(&initial)
        .map_err(|e| format!("Stop growth: {e}"))?;
    level
        .publish(world)
        .map_err(|e| format!("Restore vine: {e}"))?;
    if vine(world).map_err(|e| format!("Final mesh: {e}"))? != saved {
        return Err("Vine changed after EndPlay".into());
    }
    eprintln!("Spline growth changed={changed} restored={}", saved.len());
    Ok(())
}
