use enhanced_input::{
    ETriggerEvent as Event, FInputActionInstance, UEnhancedPlayerInput, UInputMappingContext,
};
use std::path::Path;
pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_EnhancedInput";

/// Collect action transitions without real-time delays.
fn evaluate(
    input: &mut UEnhancedPlayerInput,
    dt: f32,
) -> Result<Vec<FInputActionInstance>, String> {
    let mut events = Vec::new();
    input
        .evaluate(dt, |_, instance| {
            events.push(instance);
            Ok(1)
        })
        .map_err(|e| format!("Evaluate actions: {e}"))?;
    Ok(events)
}

/// Replay the authored context mappings and the paired hold and release action.
pub fn run(content: &Path, world: &mut ue_engine::UWorld) -> Result<(), String> {
    let config = ue_core::config::FConfigFile::read(&content.join("../Config/DefaultEngine.ini"))
        .map_err(|e| format!("Read game config: {e}"))?;
    let game = ue_engine::game_mode_base::AGameModeBase::for_world(content, &config, world)
        .map_err(|e| format!("Enhanced game: {e}"))?;
    let mut assets = ue_launch::FPlayerAssets::load(content, &game, world)
        .map_err(|e| format!("Load player assets: {e}"))?;
    let mut player = assets.bind().map_err(|e| format!("Bind player: {e}"))?;
    player
        .tick_delta(world, 0.016)
        .map_err(|e| format!("Player startup: {e}"))?;
    player
        .restore(world)
        .map_err(|e| format!("End player: {e}"))?;
    actor_input(content, world).map_err(|e| format!("Actor replay: {e}"))?;
    let root = content.join("ExampleContent/EnhancedInput/InputMappingContexts");
    for suffix in [
        "Cow1DAxis",
        "CowDigitalBool",
        "CowTriggerStates",
        "CowInputModifier",
        "Horizontal",
        "Vertical",
        "InjectingInput",
        "CowCustomInputModifier",
    ] {
        let path = root.join(format!("IMC_EnhancedInput_{suffix}.uasset"));
        let load =
            || UInputMappingContext::load(&path).map_err(|e| format!("Context {suffix}: {e}"));
        let context = load().map_err(|e| format!("Open example: {e}"))?;
        if context.mappings.is_empty() {
            return Err(format!("Empty context {suffix}"));
        }
        let key = if suffix == "Vertical" { "R" } else { "E" };
        let mut input = UEnhancedPlayerInput::new(context);
        if !input.input_key(key, [1., 0., 0.]) {
            return Err(format!("Missing {key} for {suffix}"));
        }
        let started = evaluate(&mut input, 0.125).map_err(|e| format!("Press {suffix}: {e}"))?;
        if started.first().is_none_or(|v| v.event != Event::Started) {
            return Err(format!("Inactive {suffix}"));
        }
        if suffix == "CowTriggerStates" {
            for i in 1..40 {
                if i == 20 {
                    input.rebuild_control_mappings(load().map_err(|e| format!("Rebuild: {e}"))?)
                }
                let events = evaluate(&mut input, 0.125).map_err(|e| format!("Hold: {e}"))?;
                let expected = if i == 39 {
                    Event::Triggered
                } else {
                    Event::Ongoing
                };
                if events.len() != 1
                    || events[0].event != expected
                    || events[0].elapsed != (i + 1) as f32 * 0.125
                {
                    return Err(format!("Hold step {i}: {events:?}"));
                }
            }
        }
        input.input_key(key, [0.; 3]);
        let released = evaluate(&mut input, 0.125).map_err(|e| format!("Release {suffix}: {e}"))?;

        if suffix == "CowTriggerStates" {
            let completed = evaluate(&mut input, 0.125).map_err(|e| format!("End hold: {e}"))?;
            if released.first().is_none_or(|v| v.event != Event::Triggered)
                || completed
                    .first()
                    .is_none_or(|v| v.event != Event::Completed)
            {
                return Err("Missing hold release transition".into());
            }
        }
        if suffix == "InjectingInput" {
            input
                .inject_input_for_action("IA_InjectingInput_BlueprintFunction", [0.625, 0., 0.])
                .map_err(|e| format!("Inject: {e}"))?;
            let injected = evaluate(&mut input, 0.016).map_err(|e| format!("Injection: {e}"))?;
            let ended = evaluate(&mut input, 0.016).map_err(|e| format!("End injection: {e}"))?;
            if !injected
                .iter()
                .any(|v| v.event == Event::Triggered && v.value[0] == 0.625)
                || !ended.iter().any(|v| v.event == Event::Completed)
            {
                return Err(format!(
                    "Unexpected injected state {injected:?} -> {ended:?}"
                ));
            }
        }
    }
    Ok(())
}

/// Drive a placed pressure button and route its context to the enabled movement graph.
fn actor_input(content: &Path, world: &ue_engine::UWorld) -> Result<(), String> {
    let partition = world.partition.as_ref().ok_or("No enhanced level")?;
    let mut lights = partition.local_lights.clone();
    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_EnhancedInput.umap"))
        .map_err(|e| format!("Read input map: {e}"))?;
    let bindings = ue_engine::blueprint_generated_class::FLevelScriptBindings::for_interaction(
        content, &bytes, partition,
    )
    .map_err(|e| format!("Gather input: {e}"))?;
    let mut level = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Bind input: {e}"))?;
    level
        .begin_play()
        .map_err(|e| format!("Begin input: {e}"))?;
    level
        .set_frame_delta(0.016)
        .map_err(|e| format!("Frame: {e}"))?;
    let mut enhanced = enhanced_input::FEnhancedActorInput::default();
    let mut input = ue_engine::player_input::UPlayerInput::new(
        ue_engine::input_settings::UInputSettings::project(content)
            .map_err(|e| format!("Project input: {e}"))?,
    );
    for (button, actor, key) in [
        (52, 43, "E"),
        (53, 47, "Q"),
        (55, 48, "E"),
        (56, 48, "R"),
        (57, 49, "E"),
        (58, 46, "Q"),
    ] {
        let before = level.actor_transform(actor).ok_or("No axis actor")?;
        let Some(core_uobject::frame::Value::Object(component)) =
            level.actor_property(actor, "Cow")
        else {
            return Err("Missing inherited mesh".into());
        };
        if !world.geometry.as_ref().is_some_and(|scene| {
            scene.components.iter().flatten().any(|mesh| {
                mesh.component_faces(*component)
                    .is_some_and(|faces| !faces.is_empty())
            })
        }) {
            return Err(format!("No inherited geometry on {actor}"));
        }
        level
            .process_event(button, "ButtonEnabled", &[])
            .map_err(|e| format!("Enable button: {e}"))?;
        if level.mapping_contexts().len() != 1 {
            return Err(format!("Missing mapping for {button}"));
        }
        input.input_key(key, true);
        let count = enhanced
            .tick(world, &mut level, &input, 0.016)
            .map_err(|e| format!("Press E: {e}"))?;
        let after = level.actor_transform(actor).ok_or("Lost axis actor")?;
        eprintln!(
            "Enhanced game {count} calls {:?} -> {:?}",
            before.translation, after.translation
        );
        if count == 0 || before.translation == after.translation {
            return Err(format!("Inactive movement binding {button}"));
        }
        input.input_key(key, false);
        enhanced
            .tick(world, &mut level, &input, 0.016)
            .map_err(|e| format!("Release E: {e}"))?;
        level
            .process_event(button, "ButtonDisabled", &[])
            .map_err(|e| format!("Release button: {e}"))?;
        if !level.mapping_contexts().is_empty() {
            return Err("Context leaked".into());
        }
    }
    let before = level.actor_transform(44).ok_or("No injection target")?;
    level
        .process_event(28, "ButtonPressed", &[])
        .map_err(|e| format!("Inject from button: {e}"))?;
    let count = enhanced
        .tick(world, &mut level, &input, 0.016)
        .map_err(|e| format!("Injected movement: {e}"))?;
    let after = level.actor_transform(44).ok_or("Lost injection target")?;
    eprintln!(
        "Enhanced game injected {count}: {:?} -> {:?}",
        before.translation, after.translation
    );
    if count != 1 || before.translation != after.translation {
        return Err("Negative injection crossed the wooden fence".into());
    }
    level
        .process_event(29, "ButtonPressed", &[])
        .map_err(|e| format!("Reverse injection: {e}"))?;
    let reverse = enhanced
        .tick(world, &mut level, &input, 0.016)
        .map_err(|e| format!("Reverse movement: {e}"))?;
    let moved = level.actor_transform(44).ok_or("Lost injected cow")?;
    eprintln!("Enhanced game reverse {reverse}: {:?}", moved.translation);
    if reverse != 1 || (moved.translation[0] - before.translation[0] - 50.).abs() > 1e-6 {
        return Err("Positive injection did not move away from the fence".into());
    }
    enhanced
        .tick(world, &mut level, &input, 0.016)
        .map_err(|e| format!("Complete injection: {e}"))?;
    Ok(())
}
