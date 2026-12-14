use core_uobject::{frame::Value, package::FPackage};
use std::path::Path;
use ue_engine::{blueprint_generated_class::FLevelScriptBindings, partition::UWorldPartition};

/// Exercise placed actor references, generated events, timeline curves and MID writes.
pub(super) fn run(content: &Path, partition: &UWorldPartition) -> Result<(), String> {
    let bytes = std::fs::read(content.join("Maps/ExampleProjectWelcome.umap"))
        .map_err(|e| format!("Load welcome actor bindings: {e}"))?;
    let map = FPackage::read(&bytes).map_err(|e| format!("Map exports: {e}"))?;
    let level = partition
        .persistent_level
        .as_ref()
        .ok_or("Missing level actors")?;
    let actor = |class: &str| {
        level
            .actor_exports
            .iter()
            .copied()
            .find(|&id| map.object(map.exports[id as usize - 1].class) == Ok(class))
            .ok_or_else(|| format!("No {class}"))
    };
    let button = actor("BP_ButtonLight_Bulb_Basic_C").map_err(|e| format!("Button: {e}"))?;
    let bulb = actor("BP_Light_Bulb_Basic_C").map_err(|e| format!("Bulb: {e}"))?;
    let light = map
        .exports
        .iter()
        .position(|e| e.outer == bulb && map.object(e.class) == Ok("PointLightComponent"))
        .ok_or("Missing linked bulb light")? as i32
        + 1;
    let mut components = partition.local_lights.clone();
    let bindings = FLevelScriptBindings::link(content, &bytes, partition, button)
        .map_err(|e| format!("Link level: {e}"))?;
    let mut runtime = bindings
        .instantiate(&mut components)
        .map_err(|e| format!("Spawn scripts: {e}"))?;
    let sphere = bindings
        .spheres()
        .find(|s| s.actor == button)
        .ok_or("Missing button collision")?;
    if sphere.radius != 20. || (sphere.center[2] - 140.793954).abs() > 0.001 {
        return Err(format!("Incorrect inherited shape {sphere:?}"));
    }
    let [x, y, z] = sphere.center;
    let start = [x - 100., y, z];
    let end = [x + 100., y, z];
    if runtime.line_trace_single(start, end, "Camera").is_some() {
        return Err("Button incorrectly blocked camera".into());
    }
    let hit = runtime
        .line_trace_single(start, end, "Visibility")
        .ok_or("Missed button")?;
    if (hit.result.depth - 80.).abs() > 0.001 {
        return Err(format!("Unexpected button distance {}", hit.result.depth));
    }
    let mut other = hit;
    other.component = map
        .exports
        .iter()
        .position(|e| e.outer == button && e.name == "ButtonMesh")
        .ok_or("Missing button mesh")? as i32
        + 1;
    runtime
        .process_event(button, "OnPlayerInteract", &[other.value()])
        .map_err(|e| format!("Mesh hit: {e}"))?;
    runtime
        .tick(0.)
        .map_err(|e| format!("Mesh hit tick: {e}"))?;
    if !runtime.material_parameters().is_empty() {
        return Err("Non-interactive primitive toggled button".into());
    }
    let mut input = ue_engine::blueprint_generated_class::FScriptInteraction::default();
    let prompt = input
        .update(&mut runtime, start, end, "Visibility")
        .map_err(|e| format!("Hover: {e}"))?;
    if prompt != "Press Button" {
        return Err(format!("Unexpected hover prompt {prompt:?}"));
    }
    if !input
        .press(&mut runtime)
        .map_err(|e| format!("Activate: {e}"))?
        || input
            .press(&mut runtime)
            .map_err(|e| format!("Repeat: {e}"))?
    {
        return Err("Invalid button capture".into());
    }
    let mut samples = Vec::new();
    for dt in [0., 0.125, 0.15] {
        runtime.tick(dt).map_err(|e| format!("Advance {dt}: {e}"))?;
        samples.push(runtime.light(light).ok_or("Unlinked light")?.intensity);
    }
    if samples[0] != 40000. || (samples[1] - 23379.72).abs() > 0.1 || samples[2] != 20000. {
        return Err(format!("Unexpected light curve {samples:?}"));
    }
    let emissive = Value::Struct(
        "LinearColor".into(),
        [1., 0.7, 0.3, 10.].map(Value::Float).to_vec(),
    );
    let materials = runtime.material_parameters();
    if materials.len() != 3
        || materials
            .values()
            .filter(|p| p.get("State") == Some(&Value::Float(1.)))
            .count()
            != 1
        || materials
            .values()
            .filter(|params| params.get("Emissive color") == Some(&emissive))
            .count()
            != 2
    {
        return Err(format!("Emissive mismatches {materials:?}"));
    }
    if !input
        .update(&mut runtime, start, [x - 50., y, z], "Visibility")
        .map_err(|e| format!("Leave: {e}"))?
        .is_empty()
    {
        return Err("Stale hover prompt".into());
    }
    if !input
        .release(&mut runtime)
        .map_err(|e| format!("Release: {e}"))?
    {
        return Err("Lost capture".into());
    }
    input
        .update(&mut runtime, start, end, "Visibility")
        .map_err(|e| format!("Re-enter: {e}"))?;
    input
        .press(&mut runtime)
        .map_err(|e| format!("Deactivate: {e}"))?;
    input
        .release(&mut runtime)
        .map_err(|e| format!("Final release: {e}"))?;
    if !runtime
        .material_parameters()
        .values()
        .any(|p| p.get("State") == Some(&Value::Float(0.)))
    {
        return Err("Button remained on".into());
    }
    runtime
        .tick(0.1)
        .map_err(|e| format!("Post-stop tick: {e}"))?;
    let off = runtime.light(light).ok_or("Missing final light")?;
    if off.intensity != 0. || off.color != [0.; 3] {
        return Err(format!("Light still active {off:?}"));
    }
    eprintln!(
        "Welcome Blueprint light {samples:?} -> {} MIDs={}",
        off.intensity,
        runtime.material_parameters().len()
    );
    Ok(())
}
