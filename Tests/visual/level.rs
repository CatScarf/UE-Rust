use ue_engine::{UWorld, mesh};

/// Exercise embedded level serialization and mesh resolution against the mounted editor template.
pub fn run(content: &std::path::Path) -> Result<(), String> {
    for name in ["Template_Default", "TimeOfDay_Default", "VR-Basic"] {
        load(content, name).map_err(|e| format!("Template {name}: {e}"))?;
    }
    Ok(())
}

/// Check the native actor index and resolve the selected template's mesh payloads.
fn load(content: &std::path::Path, name: &str) -> Result<(), String> {
    let path = content.join("Maps/Templates").join(format!("{name}.umap"));
    if !path
        .try_exists()
        .map_err(|e| format!("Inspect {}: {e}", path.display()))?
    {
        return Ok(());
    }
    let asset =
        asset_registry::FAssetData::read(&path).map_err(|e| format!("Template asset: {e}"))?;
    let assets = std::slice::from_ref(&asset);
    let mut world = UWorld::bounds(assets, &asset)
        .map_err(|e| format!("Open {}: {e}", asset.name))?
        .ok_or("Empty template")?;
    let partition = world
        .partition
        .as_ref()
        .ok_or("Missing template actor index")?;
    let level = partition
        .persistent_level
        .as_ref()
        .ok_or("Missing persistent level")?;
    assert_eq!(level.actor_exports.len(), world.actors.len());
    if name != "Template_Default" {
        assert!(!level.meshes.is_empty());
        return Ok(());
    }
    assert!(
        !partition.lights.is_empty()
            && !partition.sky_lights.is_empty()
            && !partition.capsules.is_empty()
    );
    let floor = level
        .meshes
        .keys()
        .copied()
        .find(|&i| partition.actors[i].label == "Floor")
        .ok_or("Missing floor")?;
    assert_eq!(partition.transforms[floor].scale, [8.; 3]);
    let default = ue_engine::materials::FMaterialDefaultPaths::load(None)
        .map_err(|e| format!("Default surface: {e}"))?;
    let scene = mesh::FStaticMeshScene::load(
        mesh::EMeshView::Source,
        partition,
        assets,
        default.as_deref(),
        |name| ue_core::paths::FPaths::engine_asset(content, name),
    )
    .map_err(|e| format!("Template scene: {e}"))?;
    if scene.components[floor].is_none() {
        return Err(format!("Missing floor geometry: {:?}", scene.unresolved));
    }
    world
        .show_geometry(scene)
        .map_err(|e| format!("Display template: {e}"))?;
    assert!(world.actors[floor].visible && world.actors[floor].size[0] > 0.);
    Ok(())
}
