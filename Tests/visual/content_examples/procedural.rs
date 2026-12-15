use ue_engine::instanced_static_mesh::UKismetProceduralMeshLibrary;

pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_ProceduralMesh";

/// Check the serialized construction results against live mesh surfaces and the native box generator.
pub fn run(content: &std::path::Path, world: &mut ue_engine::UWorld) -> Result<(), String> {
    let level = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .ok_or("No procedural level")?;
    let scene = world.geometry.as_ref().ok_or("No procedural geometry")?;
    let sphere = scene
        .components
        .iter()
        .flatten()
        .find(|mesh| {
            mesh.sections().iter().any(|section| {
                section
                    .surface
                    .as_ref()
                    .and_then(|v| v.as_ref().ok())
                    .and_then(|s| s.program.as_ref())
                    .is_some_and(|p| {
                        p.instructions
                            .iter()
                            .any(|row| row[0] == 12. && row[3] == 1.)
                    })
            })
        })
        .ok_or("No secondary UV material in the scene")?;
    let stars = sphere.texture_channel(1);
    if stars.len() != sphere.faces().len()
        || stars == sphere.texture_coordinates()
        || !stars.iter().flatten().any(|p| *p != [0.; 2])
    {
        return Err(format!(
            "Invalid secondary coordinates on {}: {} for {} faces",
            sphere.package,
            stars.len(),
            sphere.faces().len()
        ));
    }
    let mut indices = Vec::new();
    for (slot, items) in &level.attached {
        for component in items {
            let Some(mesh) = &component.procedural else {
                continue;
            };
            let [section] = mesh.sections() else {
                return Err(format!("Unexpected section count at {slot}"));
            };
            let instance = scene.components[*slot]
                .as_ref()
                .ok_or("Missing procedural instance")?;
            let count = section.triangles().len();
            eprintln!(
                "Procedural slot {slot} vertices={} triangles={count} collision={} surfaces={}",
                section.vertices().len(),
                section.collision_enabled(),
                instance.faces().len()
            );
            if count > instance.faces().len() || section.bounds().is_none() {
                return Err("Missing procedural faces".into());
            }
            if count == 1 {
                let colors = instance.vertex_colors(0);
                if colors != [[255, 0, 0, 255], [0, 0, 255, 255], [0, 255, 0, 255]] {
                    return Err(format!("Lost vertex colors: {colors:?}"));
                }
            }
            if count == 12 {
                let generated = UKismetProceduralMeshLibrary::generate_box_mesh([50.; 3])
                    .map_err(|e| format!("Generate box: {e}"))?;
                if generated.triangles() != section.triangles()
                    || generated
                        .vertices()
                        .iter()
                        .zip(section.vertices())
                        .any(|(a, b)| {
                            a.position != b.position || a.normal != b.normal || a.uv[0] != b.uv[0]
                        })
                {
                    return Err("Native box mismatch".into());
                }
            }
            if count == 5760 {
                let [pose] = component.instances.as_slice() else {
                    return Err("Missing slice transform".into());
                };
                let bounds = section.bounds().ok_or("Missing procedural bounds")?;
                let center = std::array::from_fn(|i| (bounds[0][i] + bounds[1][i]) * 0.5);
                let mut cut = mesh.clone();
                let result=UKismetProceduralMeshLibrary::slice_procedural_mesh(&mut cut,*pose,pose.position(center),pose.rotation.rotate([0.2,0.3,1.]),true,ue_engine::instanced_static_mesh::EProcMeshSliceCapOption::CreateNewSectionForCap).map_err(|e|format!("Slice example mesh: {e}"))?;
                let other = result.other_half.ok_or("Missing detached example mesh")?;
                let index = result.cap_section.ok_or("No cap on example mesh")?;
                let cap = &cut.sections()[index];
                let opposite = other.sections().last().ok_or("No detached cap")?;
                if cap.triangles().is_empty() || cap.triangles().len() != opposite.triangles().len()
                {
                    return Err("Unpaired example caps".into());
                }
                eprintln!(
                    "Procedural cut kept={} detached={} cap={}",
                    cut.sections()[0].triangles().len(),
                    other.sections()[0].triangles().len(),
                    cap.triangles().len()
                );
            }
            indices.push((count, section.collision_enabled()));
        }
    }
    indices.sort_unstable();
    if indices != [(1, false), (12, false), (284, true), (5760, false)] {
        return Err(format!(
            "Invalid procedural sections {indices:?}, errors {:?}",
            level.component_errors
        ));
    }
    player_cut(content, world).map_err(|e| format!("Local player: {e}"))?;
    exercise(content, world).map_err(|e| format!("Slice graph: {e}"))
}

/// Drive the project's original action and axis mappings through the generated Blueprint.
fn exercise(content: &std::path::Path, world: &mut ue_engine::UWorld) -> Result<(), String> {
    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_ProceduralMesh.umap"))
        .map_err(|e| format!("Read procedural map: {e}"))?;
    let partition = world.partition.as_ref().ok_or("No level")?;
    let initial = partition.local_lights.clone();
    let mut lights = initial.clone();
    let bindings = ue_engine::blueprint_generated_class::FLevelScriptBindings::for_interaction(
        content, &bytes, partition,
    )
    .map_err(|e| format!("Bind procedural level: {e}"))?;
    let mut game = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Create procedural level: {e}"))?;
    game.begin_play()
        .map_err(|e| format!("Begin procedural play: {e}"))?;
    let config = ue_core::config::FConfigFile::read(&content.join("../Config/DefaultInput.ini"))
        .map_err(|e| format!("Input config: {e}"))?;
    let mut input = ue_engine::player_input::UPlayerInput::new(
        ue_engine::input_settings::UInputSettings::read(&config)
            .map_err(|e| format!("Input mappings: {e}"))?,
    );
    let original = world
        .geometry
        .as_ref()
        .ok_or("No procedural scene")?
        .triangles();
    for cycle in 0..2 {
        if cycle != 0 {
            game.reset_components(&initial)
                .map_err(|e| format!("Reset mesh script: {e}"))?;
            game.publish(world)
                .map_err(|e| format!("Restore procedural scene: {e}"))?;
            if world
                .geometry
                .as_ref()
                .is_none_or(|scene| scene.triangles() != original)
                || !game.procedural_halves(138).is_empty()
            {
                return Err("Cut survived EndPlay".into());
            }
            game.begin_play()
                .map_err(|e| format!("Restart procedural play: {e}"))?;
            input.flush_pressed_keys();
        }
        game.publish(world)
            .map_err(|e| format!("Publish BeginPlay: {e}"))?;
        for key in ["Up", "LeftMouseButton"] {
            input.input_key(key, true);
            input
                .process_input(0.016, 90.)
                .map_err(|e| format!("Sample {key}: {e}"))?;
            let count = game
                .process_input(&mut input, false)
                .map_err(|e| format!("Dispatch {key}: {e}"))?;
            eprintln!(
                "Procedural input {key} callbacks={count} plane={:?}",
                game.component_transform(163)
            );
            input.input_key(key, false);
        }
        let halves = game.procedural_halves(138);
        let [other] = halves.as_slice() else {
            return Err(format!("Unexpected detached halves {halves:?}"));
        };
        let before = game
            .component_transform(*other)
            .ok_or("Lost detached mesh")?;
        let hulls = game
            .procedural_hulls(*other)
            .ok_or("Missing detached collision")?;
        eprintln!(
            "Procedural hulls kept={} detached={}",
            game.procedural_hulls(138).map_or(0, |v| v.len()),
            hulls.len()
        );
        if hulls.is_empty() {
            return Err("Empty detached collision".into());
        }
        game.tick_world(world, 0.016)
            .map_err(|e| format!("Detached motion: {e}"))?;
        if game
            .component_transform(*other)
            .is_none_or(|pose| pose.translation[2] >= before.translation[2])
        {
            return Err("No falling motion".into());
        }
        game.publish(world)
            .map_err(|e| format!("Publish cut: {e}"))?;
        let shape = world
            .geometry
            .as_ref()
            .and_then(|s| {
                s.components
                    .iter()
                    .flatten()
                    .find(|m| m.component_faces(*other).is_some())
            })
            .ok_or("No detached render section")?;
        let count = shape
            .component_faces(*other)
            .ok_or("Missing detached triangles")?
            .len();
        if count == 0
            || count
                != game
                    .procedural_mesh(*other)
                    .ok_or("No procedural body")?
                    .scene_proxy()
                    .mesh
                    .triangles
                    .len()
        {
            return Err("Detached geometry mismatch".into());
        }
        for _ in 0..12 {
            game.tick_world(world, 0.1)
                .map_err(|e| format!("Falling hull: {e}"))?;
        }
        let landed = game.component_transform(*other).ok_or("No settled body")?;
        eprintln!(
            "Procedural fall {:?} -> {:?}",
            before.translation, landed.translation
        );
        if landed.translation[2] >= before.translation[2]
            || landed.translation[2] < before.translation[2] - 500.
        {
            return Err("Detached hull missed the level".into());
        }

        game.tick_world(world, 0.1)
            .map_err(|e| format!("Resting contact: {e}"))?;
        let settled = game
            .component_transform(*other)
            .ok_or("Lost resting hull")?;
        if (settled.translation[2] - landed.translation[2]).abs() > 1e-4 {
            return Err("Unstable contact".into());
        }
        let detached = game.procedural_mesh(*other).ok_or("No detached sections")?;
        if detached.sections().len() != 2 || shape.component_material_slots(*other, 1).is_empty() {
            return Err("Detached cap binding lost".into());
        }
        eprintln!(
            "Procedural graph detached sections={} faces={count}",
            detached.sections().len()
        );
        use core_uobject::frame::Value;
        let bone = Value::Name("None".into());
        let Value::Vector(rest) = game
            .procedural_physics(
                *other,
                "GetPhysicsLinearVelocity",
                std::slice::from_ref(&bone),
            )
            .map_err(|e| format!("Pre-impulse speed: {e}"))?
        else {
            return Err("Missing speed".into());
        };
        let Value::Float(mass) = game
            .procedural_physics(*other, "GetMass", &[])
            .map_err(|e| format!("Detached mass: {e}"))?
        else {
            return Err("Missing mass".into());
        };
        if !mass.is_finite() || mass <= 0. {
            return Err("Invalid cut mass".into());
        }
        game.procedural_physics(
            *other,
            "AddImpulse",
            &[
                Value::Vector([20. * f64::from(mass), 0., 0.]),
                bone.clone(),
                Value::Bool(false),
            ],
        )
        .map_err(|e| format!("Slide: {e}"))?;
        game.tick_world(world, 0.05)
            .map_err(|e| format!("Slide contact: {e}"))?;
        let moved = game
            .component_transform(*other)
            .ok_or("Lost sliding hull")?;
        eprintln!("Procedural mass {mass} kg slide {:?}", moved.translation);
        if (moved.translation[0] - settled.translation[0] - (rest[0] + 20.) * 0.05).abs() > 1e-4
            || (moved.translation[2] - settled.translation[2]).abs() > 1e-4
        {
            return Err("Lost slide tangent".into());
        }
        game.procedural_physics(*other, "SetEnableGravity", &[Value::Bool(false)])
            .map_err(|e| format!("Disable gravity: {e}"))?;
        game.procedural_physics(
            *other,
            "SetMassOverrideInKg",
            &[bone.clone(), Value::Float(2.), Value::Bool(true)],
        )
        .map_err(|e| format!("Override mass: {e}"))?;
        game.procedural_physics(
            *other,
            "AddImpulse",
            &[Value::Vector([0., 0., 200.]), bone, Value::Bool(false)],
        )
        .map_err(|e| format!("Launch: {e}"))?;
        game.tick_world(world, 0.05)
            .map_err(|e| format!("Impulse flight: {e}"))?;
        let flown = game
            .component_transform(*other)
            .ok_or("Lost launched body")?;
        if (flown.translation[2] - moved.translation[2] - (rest[2] + 100.) * 0.05).abs() > 1e-4 {
            return Err("Invalid launch height".into());
        }
        game.publish(world)
            .map_err(|e| format!("Publish launched mesh: {e}"))?;
    }
    Ok(())
}

/// Trigger the same cut from local player key delivery and restore the original scene.
fn player_cut(content: &std::path::Path, world: &mut ue_engine::UWorld) -> Result<(), String> {
    let config = ue_core::config::FConfigFile::read(&content.join("../Config/DefaultEngine.ini"))
        .map_err(|e| format!("Game config: {e}"))?;
    let game = ue_engine::game_mode_base::AGameModeBase::for_world(content, &config, world)
        .map_err(|e| format!("Procedural game: {e}"))?;
    let mut assets = ue_launch::FPlayerAssets::load(content, &game, world)
        .map_err(|e| format!("Procedural player: {e}"))?;
    let mut player = assets
        .bind()
        .map_err(|e| format!("Possess procedural player: {e}"))?;
    let total = |world: &ue_engine::UWorld| world.geometry.as_ref().map(|scene| scene.triangles());
    let initial = total(world);
    player.keyboard(38, true);
    player
        .tick_delta(world, 0.016)
        .map_err(|e| format!("Rotate plane: {e}"))?;
    player
        .publish(world)
        .map_err(|e| format!("BeginPlay scene: {e}"))?;
    let before = total(world);
    player.keyboard(38, false);
    player.keyboard(1, true);
    player
        .tick_delta(world, 0.016)
        .map_err(|e| format!("Click plane: {e}"))?;
    player
        .publish(world)
        .map_err(|e| format!("Player slice: {e}"))?;
    let after = total(world);
    player.keyboard(1, false);
    player
        .tick_delta(world, 0.016)
        .map_err(|e| format!("Release slice: {e}"))?;
    player
        .restore(world)
        .map_err(|e| format!("End player slice: {e}"))?;
    eprintln!("Procedural player triangles {initial:?} -> {before:?} -> {after:?}");
    if before == after || initial != total(world) {
        return Err("Player cut or reset failed".into());
    }
    Ok(())
}
