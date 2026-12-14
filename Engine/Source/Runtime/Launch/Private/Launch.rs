#[path = "LaunchLoop.rs"]
mod launch_loop;
#[path = "LaunchPlayer.rs"]
mod player;
use std::{
    env,
    path::{Path, PathBuf},
};
use ue_core::config::FConfigFile;
use ue_engine::{UWorld, mesh};

#[derive(Default)]
struct Options {
    project: Option<PathBuf>,
    map: Option<String>,
    capture: Option<PathBuf>,
    exit_after_frame: bool,
    spectator: bool,
}

impl Options {
    /// Validate runtime launch options before opening a window.
    fn parse() -> Result<Self, String> {
        let mut result = Self::default();
        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--dx12" => {}
                "--spectator" => result.spectator = true,
                "--project" if result.project.is_none() => {
                    result.project = Some(args.next().ok_or("Missing project")?.into())
                }
                "--map" if result.map.is_none() => {
                    result.map = Some(args.next().ok_or("Missing map")?)
                }
                "--dump-frame" if result.capture.is_none() => {
                    result.capture = Some(args.next().ok_or("Missing frame path")?.into())
                }
                "--exit-after-frame" => result.exit_after_frame = true,
                _ => return Err(format!("Invalid game argument {arg}")),
            }
        }
        if result.map.is_some() && result.project.is_none() {
            return Err("--map requires --project".into());
        }
        Ok(result)
    }
}

/// Resolve a game package from the project registry without loading editor modules.
fn load(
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
        .ok_or("World Partition descriptors required")?;
    world
        .set_runtime_bounds(true)
        .map_err(|e| format!("Runtime bounds failed: {e}"))?;
    let partition = world
        .partition
        .as_ref()
        .ok_or("Missing runtime partition")?;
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
            ue_core::paths::FPaths::engine_asset(&dir.join("Content"), key)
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

/// Start a standalone D3D12 viewport with a project world or the basic scene.
fn main() -> Result<(), String> {
    tracing_subscriber::fmt()
        .with_ansi(false)
        .try_init()
        .map_err(|e| format!("Runtime tracing failed: {e}"))?;
    match slate_core::FTextLocalizationManager::initialize(false) {
        Ok(manager) => {
            tracing::info!(culture=%manager.culture.name,resources=manager.resources.len(),"Loaded localization")
        }
        Err(e) => tracing::warn!(reason=%e,"Using English UI fallback"),
    }
    let options = Options::parse().map_err(|e| format!("Runtime arguments failed: {e}"))?;
    let (world, settings) = match &options.project {
        Some(path) => load(path, options.map.as_deref())
            .map_err(|e| format!("Failed to start {}: {e}", path.display()))?,
        None => (UWorld::basic(), Default::default()),
    };
    let mut assets = if !options.spectator
        && let Some(root) = options.project.as_ref().and_then(|p| p.parent())
    {
        let content = root.join("Content");
        let config = FConfigFile::optional(&root.join("Config/DefaultEngine.ini"))
            .map_err(|e| format!("Player settings: {e}"))?;
        if let Some(config) = config {
            match ue_engine::game_mode_base::AGameModeBase::load(&content, &config)
                .and_then(|game| player::FPlayerAssets::load(&content, &game, &world))
            {
                Ok(assets) => Some(assets),
                Err(error) => {
                    tracing::warn!(%error,"No supported local player, opening spectator view");
                    None
                }
            }
        } else {
            None
        }
    } else {
        None
    };
    let player = assets
        .as_mut()
        .map(player::FPlayerAssets::bind)
        .transpose()
        .map_err(|e| format!("Player input: {e}"))?;
    launch_loop::run(world, options, settings, player).map_err(|e| format!("Game loop failed: {e}"))
}
