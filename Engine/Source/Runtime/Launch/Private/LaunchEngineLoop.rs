use std::path::Path;
use ue_core::config::FConfigFile;
use ue_engine::{UWorld, mesh};

/// Resolve a game package from the project registry without loading editor modules.
pub fn load_world(
    path: &Path,
    map: Option<&str>,
) -> Result<(UWorld, ue_engine::FPostProcessSettings), String> {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("uproject"))
    {
        return Err("Expected a .uproject descriptor".into());
    }
    ue_projects::FProjectDescriptor::read(path).map_err(|e| format!("Project read failed: {e}"))?;
    let dir = path.parent().ok_or("Missing project directory")?;
    let ini = dir.join("Config/DefaultEngine.ini");
    let config = if ini
        .try_exists()
        .map_err(|e| format!("Game config lookup failed: {e}"))?
    {
        Some(FConfigFile::read(&ini).map_err(|e| format!("Game config failed: {e}"))?)
    } else {
        None
    };
    let settings = config
        .as_ref()
        .map(ue_engine::FPostProcessSettings::from_config)
        .transpose()
        .map_err(|e| format!("Game exposure failed: {e}"))?
        .unwrap_or_default();
    let package = map
        .or_else(|| config.as_ref().and_then(FConfigFile::game_default_map))
        .ok_or("No GameDefaultMap found")?;
    let registry = asset_registry::FAssetRegistry::scan_game(&dir.join("Content"))
        .map_err(|e| format!("Content indexing failed: {e}"))?;
    for error in &registry.errors {
        tracing::warn!(%error,"Skipped package");
    }
    let level = registry
        .assets
        .iter()
        .find(|a| a.class == "World" && a.package_name == package)
        .ok_or_else(|| format!("Missing game map {package}"))?;
    let mut world = UWorld::bounds(&registry.assets, level)
        .map_err(|e| format!("Map load failed: {e}"))?
        .ok_or("Map contains no external or embedded actors")?;
    let map_bytes = std::fs::read(&level.path).map_err(|e| format!("Read map {package}: {e}"))?;
    world
        .load_world_settings(&map_bytes, false)
        .map_err(|e| format!("Runtime world settings: {e}"))?;
    world
        .set_runtime_bounds(true)
        .map_err(|e| format!("Runtime bounds failed: {e}"))?;
    let partition = world
        .partition
        .as_ref()
        .ok_or("Missing runtime partition")?;
    let mounts = ue_core::paths::FContentMounts::read(&dir.join("Content"))
        .map_err(|e| format!("Runtime mounts: {e}"))?;
    let scene = mesh::FStaticMeshScene::load(
        mesh::EMeshView::Source,
        partition,
        &registry.assets,
        ue_engine::materials::FMaterialDefaultPaths::load(config.as_ref())
            .map_err(|e| format!("Game default material: {e}"))?
            .as_deref(),
        |key| {
            if let Some(a) = registry.assets.iter().find(|a| a.package_name == key) {
                return Ok(Some(a.path.clone()));
            }
            mounts
                .resolve(key)
                .map_err(|e| format!("Runtime mount failed: {e}"))
        },
    )
    .map_err(|e| format!("Static mesh load failed: {e}"))?;
    tracing::info!(package,actors=world.actors.len(),triangles=scene.triangles(),unresolved=?scene.unresolved,"Game world loaded");
    world
        .show_geometry(scene)
        .map_err(|e| format!("Game scene failed: {e}"))?;
    Ok((world, settings))
}
