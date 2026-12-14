#[path = "LaunchLoop.rs"]
mod launch_loop;
use std::{env, path::PathBuf};
use ue_engine::UWorld;
use ue_launch as player;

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
        Some(path) => player::load_world(path, options.map.as_deref())
            .map_err(|e| format!("Failed to start {}: {e}", path.display()))?,
        None => (UWorld::basic(), Default::default()),
    };
    let mut assets = if !options.spectator
        && let Some(project) = &options.project
    {
        match player::FPlayerAssets::from_project(project, &world) {
            Ok(assets) => Some(assets),
            Err(error) => {
                tracing::warn!(%error,"No supported local player, opening spectator view");
                None
            }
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
