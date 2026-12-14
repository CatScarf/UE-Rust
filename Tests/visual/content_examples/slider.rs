#[path = "display.rs"]
mod display;
use core_uobject::frame::Value;
use ue_engine::{
    UWorld,
    blueprint_generated_class::{FLevelScriptBindings, FLevelScriptRuntime, FScriptInteraction},
    local_light::ULocalLightComponent,
    player_input::UPlayerInput,
};

/// Read a normalized value written by the graph instead of inferring it from screen pixels.
fn slider_value(runtime: &FLevelScriptRuntime<'_>) -> Result<f64, String> {
    match runtime.actor_property(33, "Value") {
        Some(Value::Double(v)) => Ok(*v),
        value => Err(format!("Missing slider value {value:?}")),
    }
}

/// Dispatch the frame through the same input stack used by the live game.
fn step(input: &mut UPlayerInput, level: &mut FLevelScriptRuntime<'_>) -> Result<usize, String> {
    input
        .process_input(0.016, 90.)
        .map_err(|e| format!("Sample input: {e}"))?;
    let count = level
        .process_input(input, false)
        .map_err(|e| format!("Dispatch actor input: {e}"))?;
    level
        .tick(0.016)
        .map_err(|e| format!("Update actor graph: {e}"))?;
    Ok(count)
}

/// Trace the actual handle and exercise wheel, drag, capture release and hover exit.
pub fn run(
    bindings: &FLevelScriptBindings,
    initial: &[ULocalLightComponent],
    world: &mut UWorld,
    renderer: &mut renderer::FSceneRenderer,
    settings: ue_engine::FPostProcessSettings,
) -> Result<(), String> {
    let mut lights = initial.to_vec();
    let mut runtime = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Create slider runtime: {e}"))?;
    let mut input = UPlayerInput::new(Default::default());
    let mut interaction = FScriptInteraction::default();
    let slot = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .and_then(|l| l.actor_exports.iter().position(|&actor| actor == 33))
        .ok_or("Missing slider actor")?;
    let faces = world
        .geometry
        .as_ref()
        .and_then(|g| g.components.get(slot))
        .and_then(Option::as_ref)
        .and_then(|m| m.component_faces(284))
        .ok_or("No slider triangles")?;
    let mut hit = None;
    for face in faces.iter().take(32) {
        let [a, b, c] = face.map(|p| p.map(f64::from));
        let center: [f64; 3] = std::array::from_fn(|i| (a[i] + b[i] + c[i]) / 3.);
        let normal: [f64; 3] = std::array::from_fn(|i| {
            let j = (i + 1) % 3;
            let k = (i + 2) % 3;
            (b[j] - a[j]) * (c[k] - a[k]) - (b[k] - a[k]) * (c[j] - a[j])
        });
        let length = normal.iter().map(|n| n * n).sum::<f64>().sqrt();
        if length < 1e-6 {
            continue;
        }
        let start = std::array::from_fn(|i| center[i] + normal[i] / length);
        let end = std::array::from_fn(|i| center[i] - normal[i] / length);
        let found = runtime
            .trace_world(world, start, end, 0, true, |actor| actor == 33)
            .map_err(|e| format!("Trace handle: {e}"))?;
        if found.is_some_and(|h| h.component == 284) {
            hit = found;
            break;
        }
    }
    let hit = hit.ok_or("No slider trace")?;
    let prompt = interaction
        .update_hit(&mut runtime, Some(hit))
        .map_err(|e| format!("Hover slider: {e}"))?;
    if prompt != "Grab" {
        return Err(format!("Unexpected grab prompt {prompt}"));
    }
    let initial_value = slider_value(&runtime).map_err(|e| format!("Initial slider: {e}"))?;
    runtime
        .tick(0.016)
        .map_err(|e| format!("Tick outside display: {e}"))?;
    if runtime.material_parameters().contains_key(&197) {
        return Err("Display active outside trigger".into());
    }
    let center = runtime
        .triggers()
        .iter()
        .find(|shape| shape.component == 40)
        .ok_or("Missing display capsule")?
        .pose
        .translation;
    runtime
        .update_overlaps(0, center, 40., 100.)
        .map_err(|e| format!("Enter display: {e}"))?;
    input.input_wheel(1.);
    let calls = step(&mut input, &mut runtime).map_err(|e| format!("Scroll: {e}"))?;
    let wheel = slider_value(&runtime).map_err(|e| format!("Wheel slider: {e}"))?;
    if calls != 1 || wheel <= initial_value {
        return Err(format!("Wheel ignored {calls} {initial_value} -> {wheel}"));
    }
    interaction
        .press(&mut runtime)
        .map_err(|e| format!("Grip: {e}"))?;
    input.mouse_delta(2., 0.);
    step(&mut input, &mut runtime).map_err(|e| format!("Slide: {e}"))?;
    step(&mut input, &mut runtime).map_err(|e| format!("Read position: {e}"))?;
    let dragged = slider_value(&runtime).map_err(|e| format!("Dragged slider: {e}"))?;
    interaction
        .release(&mut runtime)
        .map_err(|e| format!("Release slider: {e}"))?;
    interaction
        .update_hit(&mut runtime, None)
        .map_err(|e| format!("Stop hover: {e}"))?;
    input.input_wheel(-1.);
    let calls = step(&mut input, &mut runtime).map_err(|e| format!("Unfocused wheel: {e}"))?;
    if dragged <= wheel || dragged > 1. || calls != 0 {
        return Err(format!(
            "Invalid drag {wheel} -> {dragged}, inactive callbacks {calls}"
        ));
    }
    check_display(world, &mut runtime, initial, dragged, renderer, settings)
        .map_err(|e| format!("Slider output: {e}"))?;
    eprintln!("Welcome Timeline slider {initial_value} -> {wheel} -> {dragged}");
    Ok(())
}

/// Check that the volume gates the actual dynamic material and its rendered number.
fn check_display(
    world: &mut UWorld,
    runtime: &mut FLevelScriptRuntime<'_>,
    initial: &[ULocalLightComponent],
    dragged: f64,
    renderer: &mut renderer::FSceneRenderer,
    settings: ue_engine::FPostProcessSettings,
) -> Result<(), String> {
    let slot = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .and_then(|level| level.actor_exports.iter().position(|&actor| actor == 31))
        .ok_or("No display actor")?;
    let before = super::timeline::mesh(world, slot).map_err(|e| format!("Display mesh: {e}"))?;
    let original = before
        .component_text("ValueText")
        .ok_or("No ValueText label")?
        .to_owned();
    let count = before.faces().len();
    let mut probe = display::FDisplayProbe::new(before, renderer, settings)
        .map_err(|e| format!("Display camera: {e}"))?;
    let start = probe
        .draw(world, "original", false)
        .map_err(|e| format!("Initial GPU frame: {e}"))?;
    let [min, max] = ["SliderMin", "Slider Max"].map(|name| runtime.actor_property(31, name));
    let (Some(Value::Double(min)), Some(Value::Double(max))) = (min, max) else {
        return Err(format!("Missing display range {min:?} {max:?}"));
    };
    let expected = min + (max - min) * dragged;
    let Some(Value::Float(value)) = runtime
        .material_parameters()
        .get(&197)
        .and_then(|m| m.get("Value"))
    else {
        return Err("Display did not set MID.Value".into());
    };
    if (*value as f64 - expected).abs() > 0.00001 {
        return Err(format!("MID {value} expected {expected}"));
    }
    let updates = runtime
        .publish(world)
        .map_err(|e| format!("Publish display: {e}"))?;
    let mesh = super::timeline::mesh(world, slot).map_err(|e| format!("Updated display: {e}"))?;
    let label = mesh.component_text("ValueText").ok_or("No live text")?;
    let shown = label
        .parse::<f64>()
        .map_err(|e| format!("Read {label}: {e}"))?;
    if (shown - expected).abs() > 0.000001
        || mesh.faces().len() + 2 * original.len() != count + 2 * label.len()
        || updates.updated_sections == 0
    {
        return Err(format!(
            "Display {label} vs {expected}, triangles {count} -> {}, {updates:?}",
            mesh.faces().len()
        ));
    }
    let revision = mesh.position_revision();
    let changed = probe
        .draw(world, "dragged", true)
        .map_err(|e| format!("Updated GPU frame: {e}"))?;
    display::FDisplayProbe::difference(&start, &changed)
        .map_err(|e| format!("No numeric change: {e}"))?;
    eprintln!("Welcome Timeline display {original} -> {label} MID {value} {updates:?}");
    runtime
        .clear_overlaps(0)
        .map_err(|e| format!("Leave display: {e}"))?;
    if runtime.actor_tick_enabled(31) != Some(false) {
        return Err("Display still ticking after exit".into());
    }
    let repeat = runtime
        .publish(world)
        .map_err(|e| format!("Repeat frame: {e}"))?;
    if repeat.updated_sections != 0
        || super::timeline::mesh(world, slot)
            .map_err(|e| format!("Idle label: {e}"))?
            .position_revision()
            != revision
    {
        return Err("Idle display rebuilt".into());
    }
    runtime
        .set_component_text(31, 319, "")
        .map_err(|e| format!("Clear label: {e}"))?;
    runtime
        .publish(world)
        .map_err(|e| format!("Publish blank label: {e}"))?;
    if super::timeline::mesh(world, slot)
        .map_err(|e| format!("Blank label: {e}"))?
        .text_bounds("ValueText")
        .is_some()
    {
        return Err("Hidden glyphs retained".into());
    }
    let blank = probe
        .draw(world, "empty", true)
        .map_err(|e| format!("Empty GPU frame: {e}"))?;
    display::FDisplayProbe::difference(&changed, &blank)
        .map_err(|e| format!("Stale glyph coverage: {e}"))?;
    runtime
        .reset_components(initial)
        .map_err(|e| format!("End slider: {e}"))?;
    runtime
        .publish(world)
        .map_err(|e| format!("Restore display: {e}"))?;
    let restored =
        super::timeline::mesh(world, slot).map_err(|e| format!("Restored label: {e}"))?;
    if restored.component_text("ValueText") != Some(original.as_str())
        || restored.faces().len() != count
    {
        return Err("Display did not restore".into());
    }
    let last = probe
        .draw(world, "restored", true)
        .map_err(|e| format!("Restored GPU frame: {e}"))?;
    display::FDisplayProbe::difference(&blank, &last)
        .map_err(|e| format!("Missing restored glyphs: {e}"))?;
    Ok(())
}
