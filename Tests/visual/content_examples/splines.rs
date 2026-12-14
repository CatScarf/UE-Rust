use ue_engine::UWorld;

pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_Splines";

/// Verify authored distance tables, world poses and all placed spline mesh sections.
pub fn run(world: &UWorld) -> Result<(), String> {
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
    Ok(())
}
