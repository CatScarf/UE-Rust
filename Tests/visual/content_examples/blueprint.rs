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
    let bindings = FLevelScriptBindings::link(content, &bytes, level, &components, button)
        .map_err(|e| format!("Link level: {e}"))?;
    let mut runtime = bindings
        .instantiate(&mut components)
        .map_err(|e| format!("Spawn scripts: {e}"))?;
    runtime
        .process_event(button, "ButtonEnabled", &[])
        .map_err(|e| format!("Activate: {e}"))?;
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
    if materials.len() != 2
        || materials
            .values()
            .any(|params| params.get("Emissive color") != Some(&emissive))
    {
        return Err(format!("Emissive mismatches {materials:?}"));
    }
    runtime
        .process_event(button, "ButtonDisabled", &[])
        .map_err(|e| format!("Deactivate: {e}"))?;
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
