use core_uobject::frame::Value;
use std::path::Path;
use ue_engine::{UWorld, blueprint_generated_class::FLevelScriptBindings};

pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_Overview";

/// Load the requested example directly for isolated event playback.
pub fn focused(map: &Path) -> Result<(), String> {
    let content = map
        .ancestors()
        .nth(3)
        .ok_or("Missing map content directory")?;
    let folder = content.parent().ok_or("Missing project directory")?;
    let mut project = None;
    for entry in std::fs::read_dir(folder).map_err(|e| format!("List example project: {e}"))? {
        let path = entry
            .map_err(|e| format!("Read project entry: {e}"))?
            .path();
        if path.extension().is_some_and(|ext| ext == "uproject") {
            project = Some(path);
            break;
        }
    }
    let (mut world, settings) =
        ue_launch::load_world(&project.ok_or("No project descriptor")?, Some(MAP))
            .map_err(|e| format!("Open Overview: {e}"))?;
    run(content, &mut world).map_err(|e| format!("Overview events: {e}"))?;
    super::check_bindings(&world, MAP).map_err(|e| format!("Overview geometry: {e}"))?;
    let bytes = std::fs::read(map).map_err(|e| format!("Read saved camera: {e}"))?;
    world.editor_views = ue_engine::FLevelViewportInfo::read(&bytes)
        .map_err(|e| format!("Read Overview cameras: {e}"))?;
    super::render_map(&world, MAP, settings).map_err(|e| format!("Render Overview: {e}"))
}

/// Read the string actually bound to the generated component mesh.
fn label<'a>(world: &'a UWorld, actor: i32, name: &str) -> Result<&'a str, String> {
    let slot = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .and_then(|l| l.actor_exports.iter().position(|id| *id == actor))
        .ok_or("Missing example actor")?;
    super::timeline::mesh(world, slot)
        .map_err(|e| format!("Example mesh: {e}"))?
        .component_text(name)
        .ok_or_else(|| format!("Missing label {actor}.{name}"))
}

/// Play the greeting, timed counter and rocket color graph without wall-clock sleeps.
pub fn run(content: &Path, world: &mut UWorld) -> Result<(), String> {
    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_Overview.umap"))
        .map_err(|e| format!("Read Overview: {e}"))?;
    let partition = world
        .partition
        .as_ref()
        .ok_or("Missing example partition")?;
    let geometry = world.geometry.as_ref().ok_or("No Overview geometry")?;
    if !geometry.unresolved.is_empty() {
        return Err(format!(
            "Overview geometry {:?}",
            geometry.unresolved.iter().take(5).collect::<Vec<_>>()
        ));
    }
    let mut lights = partition.local_lights.clone();
    let initial = lights.clone();
    let bindings = FLevelScriptBindings::for_interaction(content, &bytes, partition)
        .map_err(|e| format!("Bind Overview: {e}"))?;
    let mut level = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Instantiate Overview: {e}"))?;
    level
        .begin_play()
        .map_err(|e| format!("Begin Overview: {e}"))?;
    level
        .publish(world)
        .map_err(|e| format!("Publish greeting: {e}"))?;
    let greeting = label(world, 43, "HelloWorld").map_err(|e| format!("Greeting: {e}"))?;
    if greeting != "Hello World!" {
        return Err(format!("Unexpected greeting {greeting}"));
    }
    let mut colors = Vec::new();
    for frame in 1..=9 {
        level
            .tick(0.25)
            .map_err(|e| format!("Overview frame {frame}: {e}"))?;
        let counter = frame / 4;
        if level.actor_property(47, "IntegerVariable") != Some(&Value::Int(counter))
            || level.pending_latent_actions(47) != Some(usize::from(frame % 4 != 0))
        {
            return Err(format!(
                "Counter frame {frame}: {:?} pending {:?}",
                level.actor_property(47, "IntegerVariable"),
                level.pending_latent_actions(47)
            ));
        }
        level
            .publish(world)
            .map_err(|e| format!("Publish frame {frame}: {e}"))?;
        let shown = label(world, 47, "Time").map_err(|e| format!("Counter label: {e}"))?;
        if shown != counter.to_string() {
            return Err(format!("Counter mismatch {frame} -> {shown}"));
        }
        let color = level
            .material_parameters()
            .get(&158)
            .ok_or("Missing rocket material")?
            .clone();
        if colors.last() != Some(&color) {
            colors.push(color)
        }
    }
    if colors.len() < 2 {
        return Err("Rocket color did not change".into());
    }
    eprintln!(
        "Overview greeting=Hello World! counter=2 rocket colors={}",
        colors.len()
    );
    level
        .reset_components(&initial)
        .map_err(|e| format!("End Overview: {e}"))?;
    level
        .publish(world)
        .map_err(|e| format!("Restore example: {e}"))?;
    if level.pending_latent_actions(47) != Some(0)
        || label(world, 47, "Time").map_err(|e| format!("Restored time: {e}"))? != "0"
    {
        return Err("Latent action or text survived play".into());
    }
    Ok(())
}
