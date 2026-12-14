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
    world: &UWorld,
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
    eprintln!("Welcome Timeline slider {initial_value} -> {wheel} -> {dragged}");
    Ok(())
}
