use ue_engine::instanced_static_mesh::UKismetProceduralMeshLibrary;

pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_ProceduralMesh";

/// Check the serialized construction results against live mesh surfaces and the native box generator.
pub fn run(world: &ue_engine::UWorld) -> Result<(), String> {
    let level = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .ok_or("No procedural level")?;
    let scene = world.geometry.as_ref().ok_or("No procedural geometry")?;
    let sphere = scene
        .components
        .iter()
        .flatten()
        .find(|mesh| {
            mesh.sections().iter().any(|section| {
                section
                    .surface
                    .as_ref()
                    .and_then(|v| v.as_ref().ok())
                    .and_then(|s| s.program.as_ref())
                    .is_some_and(|p| {
                        p.instructions
                            .iter()
                            .any(|row| row[0] == 12. && row[3] == 1.)
                    })
            })
        })
        .ok_or("No secondary UV material in the scene")?;
    let stars = sphere.texture_channel(1);
    if stars.len() != sphere.faces().len()
        || stars == sphere.texture_coordinates()
        || !stars.iter().flatten().any(|p| *p != [0.; 2])
    {
        return Err(format!(
            "Invalid secondary coordinates on {}: {} for {} faces",
            sphere.package,
            stars.len(),
            sphere.faces().len()
        ));
    }
    let mut indices = Vec::new();
    for (slot, items) in &level.attached {
        for component in items {
            let Some(mesh) = &component.procedural else {
                continue;
            };
            let [section] = mesh.sections() else {
                return Err(format!("Unexpected section count at {slot}"));
            };
            let instance = scene.components[*slot]
                .as_ref()
                .ok_or("Missing procedural instance")?;
            let count = section.triangles().len();
            eprintln!(
                "Procedural slot {slot} vertices={} triangles={count} collision={} surfaces={}",
                section.vertices().len(),
                section.collision_enabled(),
                instance.faces().len()
            );
            if count > instance.faces().len() || section.bounds().is_none() {
                return Err("Missing procedural faces".into());
            }
            if count == 1 {
                let colors = instance.vertex_colors(0);
                if colors != [[255, 0, 0, 255], [0, 0, 255, 255], [0, 255, 0, 255]] {
                    return Err(format!("Lost vertex colors: {colors:?}"));
                }
            }
            if count == 12 {
                let generated = UKismetProceduralMeshLibrary::generate_box_mesh([50.; 3])
                    .map_err(|e| format!("Generate box: {e}"))?;
                if generated.triangles() != section.triangles()
                    || generated
                        .vertices()
                        .iter()
                        .zip(section.vertices())
                        .any(|(a, b)| {
                            a.position != b.position || a.normal != b.normal || a.uv[0] != b.uv[0]
                        })
                {
                    return Err("Native box mismatch".into());
                }
            }
            indices.push((count, section.collision_enabled()));
        }
    }
    indices.sort_unstable();
    if indices != [(1, false), (12, false), (284, true), (5760, false)] {
        return Err(format!(
            "Invalid procedural sections {indices:?}, errors {:?}",
            level.component_errors
        ));
    }
    Ok(())
}
