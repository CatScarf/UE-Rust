use ue_engine::UWorld;

pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_Splines";

/// Verify authored distance tables, world poses and all placed spline mesh sections.
pub fn run(content: &std::path::Path, world: &mut UWorld) -> Result<(), String> {
    let level = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .ok_or("Missing spline level")?;
    for (id, count, length) in [
        (229, 5, 417.09909),
        (230, 4, 273.26031),
        (231, 21, 726.23016),
        (232, 5, 330.63513),
    ] {
        let component = level
            .splines
            .get(&id)
            .ok_or_else(|| format!("Missing spline {id}: {:?}", level.component_errors))?;
        let curves = &component.curves;
        if curves.point_count() != count || (curves.length() - length).abs() > 0.001 {
            return Err(format!("Invalid spline {id} length {}", curves.length()));
        }
        let mut prev = None;
        for step in 0..=32 {
            let d = curves.length() * f64::from(step) / 32.;
            let pose = component
                .transform_at_distance(d, true)
                .map_err(|e| format!("Sample {id}: {e}"))?;
            if prev == Some(pose.translation) || !pose.translation.iter().all(|v| v.is_finite()) {
                return Err(format!("Invalid spline {id} step {step}"));
            }
            prev = Some(pose.translation);
        }
    }
    let geometry = world.geometry.as_ref().ok_or("Missing spline geometry")?;
    if !geometry.unresolved.is_empty() {
        return Err(format!(
            "Spline geometry {:?}",
            geometry
                .unresolved
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .take(8)
                .collect::<Vec<_>>()
        ));
    }
    for id in 233..=235 {
        let faces = geometry
            .components
            .iter()
            .flatten()
            .find_map(|mesh| mesh.component_faces(id))
            .ok_or_else(|| format!("No spline mesh {id}"))?;
        if faces.is_empty() || faces.iter().flatten().flatten().any(|v| !v.is_finite()) {
            return Err(format!("Invalid spline mesh {id}"));
        }
        eprintln!("Spline component={id} triangles={}", faces.len());
    }
    interact(content, world).map_err(|e| format!("Spline interactions: {e}"))?;
    let (view, effects) = trace(content, world).map_err(|e| format!("Spline effects: {e}"))?;
    animate(content, world, &view, &effects).map_err(|e| format!("Animated spline: {e}"))
}

/// Run the pressure plate, player possession, animated meshes and lights in one world.
fn interact(content: &std::path::Path, world: &mut UWorld) -> Result<(), String> {
    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_Splines.umap"))
        .map_err(|e| format!("Read lantern map: {e}"))?;
    let partition = world.partition.as_ref().ok_or("Missing lantern world")?;
    let initial = partition.local_lights.clone();
    let mut lights = initial.clone();
    let bindings = ue_engine::blueprint_generated_class::FLevelScriptBindings::for_interaction(
        content, &bytes, partition,
    )
    .map_err(|e| format!("Link moving spline: {e}"))?;
    let mut level = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Instantiate lanterns: {e}"))?;
    level.bind_default_character("PlayerCharacter_C");
    level
        .begin_play()
        .map_err(|e| format!("Activate moving spline: {e}"))?;
    let home = level.actor_transform(42).ok_or("Missing fish spawn")?;
    let mut camera = None;
    let mut first = None::<Vec<[f64; 3]>>;
    let config = ue_core::config::FConfigFile::read(
        &content
            .parent()
            .ok_or("No project")?
            .join("Config/DefaultInput.ini"),
    )
    .map_err(|e| format!("Read axes: {e}"))?;
    let settings = ue_engine::input_settings::UInputSettings::read(&config)
        .map_err(|e| format!("Pawn mappings: {e}"))?;
    let mut input = ue_engine::player_input::UPlayerInput::new(settings);
    input.input_key("W", true);
    input.input_key("D", true);
    let mut plate = level
        .triggers()
        .iter()
        .find(|t| t.actor == 35 && t.component == 24)
        .ok_or("Missing pressure plate")?
        .pose
        .translation;
    plate[2] += 75.;
    level
        .update_overlaps(0, plate, 40., 100.)
        .map_err(|e| format!("Press button: {e}"))?;
    level
        .tick_world(world, 0.25)
        .map_err(|e| format!("Pressure timeline: {e}"))?;
    if level.controlled_character() != Some(42) {
        return Err("Button did not possess fish".into());
    }
    for i in 0..=12 {
        input
            .process_input(0.25, 90.)
            .map_err(|e| format!("Read pawn input: {e}"))?;
        level
            .set_frame_delta(0.25)
            .map_err(|e| format!("Pawn time: {e}"))?;
        let count = level
            .process_input(&mut input, false)
            .map_err(|e| format!("Pawn axes {i}: {e}"))?;
        if count < 3 {
            return Err(format!("Expected three pawn axes, got {count}"));
        }
        level
            .tick_world(world, 0.25)
            .map_err(|e| format!("Lantern frame {i}: {e}"))?;
        level
            .publish(world)
            .map_err(|e| format!("Publish lanterns: {e}"))?;
        let eye = level
            .controlled_view()
            .ok_or("Missing spring arm")?
            .cam_position;
        if eye.iter().any(|x| !x.is_finite()) || camera == Some(eye) {
            return Err(format!("Invalid camera frame {i}: {eye:?}"));
        }
        camera = Some(eye);
        let positions = (266..=269)
            .map(|id| {
                level
                    .component_transform(id)
                    .map(|pose| pose.translation)
                    .ok_or_else(|| format!("Missing lantern {id}"))
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Lanterns: {e}"))?;
        if positions.windows(2).any(|p| (p[1][0] - p[0][0]).abs() < 1.) {
            return Err(format!("Collapsed spline: {positions:?}"));
        }
        for j in 0..4 {
            let pose = level
                .component_transform(266 + j)
                .ok_or("Missing lantern pose")?;
            let light = level.light(204 + j).ok_or("Missing attached light")?;
            let owner = world.partition.as_ref().ok_or("No light owner")?.transforms[light.owner];
            let position = light.world_transform(owner).translation;
            let offset = pose.inverse_position(position);
            if offset
                .iter()
                .zip([0., 0., -40.])
                .any(|(a, b)| (a - b).abs() > 0.001)
            {
                return Err(format!("Lantern {j} light offset {offset:?}"));
            }
        }
        if i == 4 {
            first = Some(positions.clone())
        }
        if i == 12 {
            let velocity = level
                .character_velocity(42)
                .ok_or("No movement component")?;
            let pose = level.actor_transform(42).ok_or("No pawn")?;
            let head = level.component_transform(271).ok_or("No head")?;
            let tail = level.component_transform(235).ok_or("No body")?;
            if velocity == [0.; 3]
                || pose.translation == home.translation
                || pose.rotation == home.rotation
                || head.rotation != tail.rotation
                || head.rotation == pose.rotation
            {
                return Err(format!(
                    "Fish pose {pose:?} head {head:?} body {tail:?} velocity {velocity:?}"
                ));
            }
            let start = first.as_ref().ok_or("No first lantern frame")?;
            if start
                .iter()
                .zip(&positions)
                .any(|(a, b)| a == b || b.iter().any(|x| !x.is_finite()))
            {
                return Err(format!("Lanterns stationary: {positions:?}"));
            }
            eprintln!(
                "Spline lanterns: {} moving meshes with attached lights across {} frames",
                positions.len(),
                i + 1
            );
        }
    }
    level
        .clear_overlaps(0)
        .map_err(|e| format!("Leave pressure plate: {e}"))?;
    input.input_key("Q", true);
    input
        .process_input(0.016, 90.)
        .map_err(|e| format!("Return input: {e}"))?;
    level
        .process_input(&mut input, false)
        .map_err(|e| format!("Return possession: {e}"))?;
    if level.controlled_character().is_some()
        || level.actor_transform(42) != Some(home)
        || level.character_velocity(42) != Some([0.; 3])
        || level.controlled_view().is_some()
    {
        return Err(format!(
            "Failed to return pawn: {:?}, {:?}",
            level.controlled_character(),
            level.actor_transform(42)
        ));
    }
    let mut player = ue_engine::character::ACharacter::default();
    let mut movement = ue_engine::character_movement::UCharacterMovementComponent {
        max_walk_speed: 0.,
        ..Default::default()
    };
    level.update_default_player(&mut player, &mut movement);
    if movement.max_walk_speed != 600. {
        return Err(format!(
            "Level graph did not restore walk speed: {}",
            movement.max_walk_speed
        ));
    }
    eprintln!(
        "Spline pawn: plate, movement axes, attached body, spring arm, Q reset and walk speed passed"
    );
    level
        .reset_components(&initial)
        .map_err(|e| format!("Reset moving spline: {e}"))?;
    level
        .publish(world)
        .map_err(|e| format!("Restore lanterns: {e}"))?;
    Ok(())
}

/// Check the moving Cascade origin, fractional emission, ribbon history and light lifetime.
fn trace(
    content: &std::path::Path,
    world: &mut UWorld,
) -> Result<(ue_engine::FSceneView, ue_launch::FNiagaraWorldManager), String> {
    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_Splines.umap"))
        .map_err(|e| format!("Read trail package: {e}"))?;
    let partition = world.partition.as_ref().ok_or("Missing trail world")?;
    let initial = partition.local_lights.clone();
    let mut lights = initial.clone();
    let bindings = ue_engine::blueprint_generated_class::FLevelScriptBindings::link(
        content, &bytes, partition, 38,
    )
    .map_err(|e| format!("Link trail: {e}"))?;
    let mut level = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Create trail: {e}"))?;
    level
        .begin_play()
        .map_err(|e| format!("Start trail: {e}"))?;
    for i in 0..16 {
        level
            .tick(1. / 64.)
            .map_err(|e| format!("Trail {i}: {e}"))?
    }
    level
        .publish(world)
        .map_err(|e| format!("Publish trail: {e}"))?;
    let trail = level
        .sprite_batches()
        .find(|b| b.ribbon)
        .ok_or("Missing ribbon")?;
    let lengths: Vec<_> = level.sprite_batches().map(|b| b.particles.len()).collect();
    if trail.particles.len() != 26
        || lengths.len() != 4
        || world.sprite_lights.len() != 1
        || trail.particles.first().map(|p| p.position) == trail.particles.last().map(|p| p.position)
    {
        return Err(format!(
            "Incorrect trail {lengths:?}, lights {}",
            world.sprite_lights.len()
        ));
    }
    let mut effects = ue_launch::FNiagaraWorldManager::default();
    effects
        .tick_level(content, &level, 0.)
        .map_err(|e| format!("Publish trail particles: {e}"))?;
    let origin = trail.particles[0].position;
    let mut view =
        ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, 640, 360), 0., 0.3, 1.);
    view.origin = std::array::from_fn(|i| origin[i] - view.forward[i] * 500.);
    let mut renderer = niagara::FNiagaraRendererSprites::default();
    let mut frame = rhi::FRHIMeshBatch::default();
    renderer
        .append(content, &view, &effects.sprites, &mut frame)
        .map_err(|e| format!("Draw trail sprites: {e}"))?;
    let first = frame.indices.len();
    renderer
        .append_ribbons(content, &view, &effects.ribbons, &mut frame)
        .map_err(|e| format!("Draw spline ribbon: {e}"))?;
    let sections: Vec<_> = frame.sections.iter().map(|s| (s.blend, s.count)).collect();
    let fades: Vec<_> = sections
        .iter()
        .filter_map(|(blend, _)| match blend {
            rhi::ERHIMeshBlend::DepthFade {
                distance,
                translucent: false,
            } => Some(*distance),
            _ => None,
        })
        .collect();
    if fades != [300.]
        || frame.indices.len() != first + 150
        || sections.len() != 4
        || sections
            .iter()
            .filter(|s| s.0 == rhi::ERHIMeshBlend::Translucent)
            .count()
            != 1
        || frame.sections.iter().any(|s| {
            s.texture.as_ref().is_none_or(|t| {
                t.levels
                    .first()
                    .is_none_or(|pixels| pixels.as_chunks::<4>().0.iter().all(|v| v[3] == 0))
            })
        })
    {
        return Err(format!("Invalid spline draw sections {sections:?}"));
    }
    eprintln!("Spline particle sections {sections:?}");
    eprintln!(
        "Spline Cascade particles={lengths:?} lights={}",
        world.sprite_lights.len()
    );
    level
        .reset_components(&initial)
        .map_err(|e| format!("End trail: {e}"))?;
    level
        .publish(world)
        .map_err(|e| format!("Clear trail: {e}"))?;
    if !world.sprite_lights.is_empty() {
        return Err("Stale particle lights".into());
    }
    Ok((view, effects))
}

/// Read an independent copy of the moving vine's triangle stream.
fn vine(world: &UWorld) -> Result<Vec<ue_engine::mesh::Triangle>, String> {
    world
        .geometry
        .as_ref()
        .and_then(|g| {
            g.components
                .iter()
                .flatten()
                .find_map(|m| m.component_faces(233))
        })
        .map(|v| v.to_vec())
        .ok_or_else(|| "No vine mesh".to_owned())
}

/// Execute the authored growth track and check that EndPlay restores the original pose.
fn animate(
    content: &std::path::Path,
    world: &mut UWorld,
    view: &ue_engine::FSceneView,
    effects: &ue_launch::FNiagaraWorldManager,
) -> Result<(), String> {
    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_Splines.umap"))
        .map_err(|e| format!("Read spline package: {e}"))?;
    let partition = world.partition.as_ref().ok_or("Missing spline partition")?;
    let initial = partition.local_lights.clone();
    let mut lights = initial.clone();
    let bindings = ue_engine::blueprint_generated_class::FLevelScriptBindings::link(
        content, &bytes, partition, 39,
    )
    .map_err(|e| format!("Link vine: {e}"))?;
    let mut level = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Instantiate vine: {e}"))?;
    level.begin_play().map_err(|e| format!("Start vine: {e}"))?;
    let saved = vine(world).map_err(|e| format!("Saved geometry: {e}"))?;
    let mut previous = saved.clone();
    let mut changed = 0;
    let mut proxy = renderer::FSkeletalMeshSceneProxy::default();
    let mut sprites = niagara::FNiagaraRendererSprites::default();
    let mut original = None::<rhi::FRHIMeshDepth>;
    for i in 1..=16 {
        level
            .tick(0.5)
            .map_err(|e| format!("Growth frame {i}: {e}"))?;
        level
            .publish(world)
            .map_err(|e| format!("Vine mesh {i}: {e}"))?;
        let next = vine(world).map_err(|e| format!("Read frame {i}: {e}"))?;
        if next != previous {
            changed += 1;
            if changed <= 2 {
                let scene = proxy
                    .draw_dynamic(None, world, view, 10., |frame| {
                        sprites
                            .append(content, view, &effects.sprites, frame)
                            .map_err(|e| format!("Trail sprites: {e}"))?;
                        sprites
                            .append_ribbons(content, view, &effects.ribbons, frame)
                            .map_err(|e| format!("Trail ribbons: {e}"))
                    })
                    .map_err(|e| format!("Particle occlusion: {e}"))?
                    .and_then(|d| d.scene_depth)
                    .ok_or("Missing particle depth")?;
                if let Some(old) = &original {
                    let same = |a: &Option<rhi::FRHIDepthStream>,
                                b: &Option<rhi::FRHIDepthStream>| {
                        a.as_ref()
                            .zip(b.as_ref())
                            .is_some_and(|(a, b)| std::sync::Arc::ptr_eq(&a.vertices, &b.vertices))
                    };
                    if !same(&scene.stationary, &old.stationary)
                        || same(&scene.moving, &old.moving)
                        || scene.moving.is_none()
                        || old.moving.is_none()
                    {
                        return Err("Spline motion invalidated stationary particle occluders or left stale vertices".into());
                    }
                    eprintln!(
                        "Spline retained depth triangles={} animated={}",
                        scene.stationary.as_ref().map_or(0, |s| s.indices.len() / 3),
                        scene.moving.as_ref().map_or(0, |s| s.indices.len() / 3)
                    );
                }
                original = Some(scene);
            }
        }
        previous = next;
    }
    if changed < 2 {
        return Err(format!(
            "No growth, value {:?}",
            level.actor_property(39, "Growth value")
        ));
    }
    level
        .reset_components(&initial)
        .map_err(|e| format!("Stop growth: {e}"))?;
    level
        .publish(world)
        .map_err(|e| format!("Restore vine: {e}"))?;
    if vine(world).map_err(|e| format!("Final mesh: {e}"))? != saved {
        return Err("Vine changed after EndPlay".into());
    }
    eprintln!("Spline growth changed={changed} restored={}", saved.len());
    Ok(())
}
