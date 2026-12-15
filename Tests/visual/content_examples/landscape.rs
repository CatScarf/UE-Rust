pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_Input_Examples";

/// Verify all saved tiles through the live scene and cast a ray against the transformed terrain.
pub fn run(world: &ue_engine::UWorld) -> Result<(), String> {
    let partition = world
        .partition
        .as_ref()
        .ok_or("Missing landscape partition")?;
    let level = partition
        .persistent_level
        .as_ref()
        .ok_or("Missing terrain level")?;
    let slot = level
        .actor_exports
        .iter()
        .position(|id| *id == 197)
        .ok_or("No pasture")?;
    let mesh = world
        .geometry
        .as_ref()
        .and_then(|scene| scene.components.get(slot))
        .and_then(|v| v.as_ref())
        .ok_or_else(|| format!("No landscape mesh for {}", partition.actors[slot].class))?;
    let mut total = 0;
    for id in 198..=233 {
        let faces = mesh
            .component_faces(id)
            .ok_or_else(|| format!("Missing tile {id}"))?;
        if faces.len() != 2 * 63 * 63 {
            return Err(format!("Invalid terrain size {}", faces.len()));
        }
        total += faces.len();
        let face = faces[faces.len() / 2];
        let point =
            std::array::from_fn(|axis| face.iter().map(|v| f64::from(v[axis])).sum::<f64>() / 3.);
        let [x, y, z] = point;
        let height = mesh
            .landscape
            .as_ref()
            .ok_or("Missing height field")?
            .height_at_location(partition.transforms[slot], point)
            .map_err(|e| format!("Sample tile {id}: {e}"))?
            .ok_or("No ground at centroid")?;
        if (height - z).abs() > 0.1 {
            return Err(format!("Terrain sample mismatch {id}: {height} vs {z}"));
        }
        let ray = ue_engine::scene_query::FPhysicsRay::segment(
            [x, y, z + 500.],
            [x, y, z - 500.],
            "Visibility",
            false,
        )
        .ok_or("Invalid ground ray")?;
        let hit = world
            .line_trace_single_by_channel(&ray, |actor| actor == 197)
            .ok_or_else(|| format!("Ground miss {id}"))?;
        if (hit.result.location[2] - z).abs() > 0.1 {
            return Err(format!("Height mismatch {id}"));
        }
    }
    eprintln!("Landscape triangles={total} tiles=36");
    Ok(())
}
