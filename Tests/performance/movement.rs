#[path = "top_down.rs"]
mod top_down;

/// Exercise a configured local player's callbacks and scene collision without a window or GPU.
pub fn run(world: &ue_engine::UWorld, project: &std::path::Path) -> Result<(), String> {
    let Some(partition) = &world.partition else {
        return Ok(());
    };
    if partition.capsules.is_empty() {
        return Ok(());
    }
    let mut assets = ue_launch::FPlayerAssets::from_project(project, world)
        .map_err(|e| format!("Prepare benchmark player: {e}"))?;
    let mut player = assets
        .bind()
        .map_err(|e| format!("Bind benchmark player: {e}"))?;
    if project.file_stem().is_some_and(|s| s == "TP_TopDownBP") {
        return top_down::run(world, &mut player).map_err(|e| format!("TopDown: {e}"));
    }
    if project.file_stem().is_some_and(|s| s == "TP_ThirdPersonBP") {
        return crate::third_person::run(world, &mut player)
            .map_err(|e| format!("Third person: {e}"));
    }
    let mut elapsed = std::time::Duration::ZERO;
    let mut landings = 0;
    let mut callbacks = 0;
    let mut peak = player.movement_state().0.position[2];
    let mut ground = None;
    let mut jumping = false;
    let mut landing = false;
    let mut walking = false;
    let mut previous = None;
    let mut changed = false;
    let mut stationary = None;
    let template = project.file_stem().is_some_and(|s| s == "TP_FirstPersonBP");
    if template {
        let manager = player.camera_manager();
        let up = manager.process_view_rotation([0.; 3], [85., 0., 0.]);
        let down = manager.process_view_rotation([0.; 3], [-85., 0., 0.]);
        if up[0] != 80. || down[0] != 290. {
            return Err(format!("Unresolved camera manager limits {up:?}/{down:?}"));
        }
    }
    for i in 0..240 {
        match i {
            60 => {
                ground = Some(player.movement_state().0.position[2]);
                player.keyboard(32, true);
            }
            61 => {
                player.keyboard(32, false);
            }
            120 => {
                player.keyboard(87, true);
            }
            220 => {
                player.keyboard(87, false);
            }
            _ => {}
        }
        let falling = player.movement_state().1.falling;
        let start = std::time::Instant::now();
        let view = player
            .tick_delta(world, 1. / 60.)
            .map_err(|e| format!("Player frame {i}: {e}"))?;
        elapsed += start.elapsed();
        if template && matches!(i, 90 | 150) {
            let render = std::time::Instant::now();
            let rect = slate_core::Rect::new(0, 0, 640, 360);
            let mut camera = ue_engine::FSceneView::orbit(rect, 0., 0., 1.);
            let mut looking_down = view;
            looking_down.cam_rotation[0] = -70.;
            camera.perspective(looking_down, player.camera_zoom());
            let draw = player
                .draw_character(world, &camera)
                .map_err(|e| format!("Player render {i}: {e}"))?
                .ok_or("No owner draw")?;
            if draw.vertices.is_empty()
                || draw.indices.is_empty()
                || draw
                    .indices
                    .iter()
                    .any(|&i| i as usize >= draw.vertices.len())
                || draw.scene_depth.is_none()
                || draw.sections.is_empty()
                || !draw.sections.iter().all(|section| {
                    section.texture.as_ref().is_some_and(|tex| {
                        tex.extent == [1024, 1024]
                            && tex.levels.len() == 11
                            && tex.levels.last().is_some_and(|m| m.len() == 4)
                    })
                })
                || draw
                    .vertices
                    .iter()
                    .any(|v| !v.position.iter().all(|p| p.is_finite()))
            {
                return Err(format!("Invalid owner geometry at {i}"));
            }
            if let Some(fixed) = draw
                .scene_depth
                .as_ref()
                .and_then(|depth| depth.stationary.as_ref())
            {
                if stationary
                    .as_ref()
                    .is_some_and(|previous| !std::sync::Arc::ptr_eq(previous, &fixed.vertices))
                {
                    return Err("Camera motion rebuilt the stationary depth stream".into());
                }
                stationary = Some(fixed.vertices.clone());
            }
            eprintln!(
                "Movement owner vertices={} triangles={} frame={i} prepare={:?}",
                draw.vertices.len(),
                draw.indices.len() / 3,
                render.elapsed()
            );
        }
        let (movement, character, dispatched) = player.movement_state();
        callbacks += dispatched;
        if template {
            let animation = player.animation().ok_or("Missing character animation")?;
            let rig = animation
                .rig_stats()
                .next()
                .ok_or("Missing locomotion rig")?;
            if rig.solves != 1
                || rig.adjustments != 3
                || rig.traces != if character.falling { 0 } else { 2 }
            {
                return Err(format!(
                    "Rig at {i}, falling={}: {rig:?}",
                    character.falling
                ));
            }
            if matches!(i, 35 | 90 | 150) {
                eprintln!("Movement rig {i} {rig:?}")
            }
            let state = animation.state().ok_or("No active character state")?;
            jumping |= state == "Jump" && character.falling;
            landing |= jumping && state == "Land" && !character.falling;
            walking |= i > 120 && state == "Locomotion" && movement.acceleration[0] > 0.;
            let mut meshes = animation.components();
            let body = meshes.next().ok_or("No character body")?;
            let child = meshes.find(|m| m.visible_to(true)).ok_or("No owner mesh")?;
            if body.visible_to(true) || child.visible_to(false) {
                return Err("Incorrect mesh ownership".into());
            }
            let head = child.bone_world("head").ok_or("No animated head")?;
            let camera = child.camera().ok_or("No attached player camera")?;
            let offset = head.inverse_position(view.cam_position.map(f64::from));
            if (offset[0] - 2.79388).abs() > 0.001
                || (offset[1] - 5.88072).abs() > 0.001
                || offset[2].abs() > 0.001
                || camera.first_person_field_of_view != Some(70.)
                || camera.first_person_scale != Some(0.6)
            {
                return Err(format!("Incorrect view attachment {offset:?} at {i}"));
            }
            if !head.translation.iter().all(|v| v.is_finite()) {
                return Err(format!("Invalid camera attachment frame {i}"));
            }
            let bone = body
                .mesh
                .reference_skeleton
                .find_bone_index("foot_l")
                .ok_or("Missing left foot")?;
            let foot = body.transforms()[bone].translation;
            if previous.is_some_and(|last: [f64; 3]| (last[2] - foot[2]).abs() > 0.01) {
                changed = true
            }
            previous = Some(foot);
            let copied = child.transforms().get(bone).ok_or("Missing copied foot")?;
            if foot
                .iter()
                .zip(copied.translation)
                .any(|(a, b)| (a - b).abs() > 1e-5)
            {
                return Err(format!("Child pose lag at frame {i}"));
            }
        }
        if falling && !character.falling {
            landings += 1
        }
        peak = peak.max(movement.position[2]);
    }
    if template {
        material(project).map_err(|e| format!("Movement material: {e}"))?;
    }
    if template && !(jumping && landing && walking && changed) {
        return Err(format!(
            "Player animation jump={jumping} land={landing} walk={walking} motion={changed}"
        ));
    }
    let movement = player.movement_state().0;
    eprintln!(
        "Movement per frame {:?}, callbacks={callbacks} landings={landings} ground={ground:?} peak={peak:.2} end={:?}",
        elapsed / 240,
        movement.position
    );
    if !movement
        .position
        .iter()
        .chain(&movement.velocity)
        .all(|v| v.is_finite())
    {
        return Err("Nonfinite character pose or velocity".into());
    }
    Ok(())
}

/// Verify child material overrides, live texture pruning and wrapped mesh coordinates.
fn material(project: &std::path::Path) -> Result<(), String> {
    let content = project
        .parent()
        .ok_or("No template directory")?
        .join("Content");
    let path = "/Game/Characters/Mannequins/Materials/Manny/MI_Manny_02_New";
    let mounts = ue_core::paths::FContentMounts::read(&content)
        .map_err(|e| format!("Template mounts: {e}"))?;
    let resolve = |package: &str| mounts.resolve(package);
    let file = resolve(path)
        .map_err(|e| format!("Template material: {e}"))?
        .ok_or("No game mount")?;
    let program = ue_engine::material_input::FMaterialGraph::vertex_colors(&file, path, resolve)
        .map_err(|e| format!("Compile child tint: {e}"))?;
    let textures: Vec<_> = program
        .textures()
        .filter_map(|s| s.rsplit('/').next())
        .collect();
    if textures.len() != 2
        || !textures.contains(&"T_Manny_02_D")
        || !textures.contains(&"T_Manny_02_MRA")
    {
        return Err(format!("Incorrect owner texture bindings: {textures:?}"));
    }
    let spatial = &program.first_person;
    let eye = [0.; 3];
    let object = [0., 0., -85.];
    if !spatial.masked()
        || spatial.visible(eye, object, eye, true)
        || !spatial.visible(eye, object, eye, false)
        || !spatial.visible([50., 0., 0.], object, eye, true)
    {
        return Err("Incorrect first-person opacity".into());
    }
    let near = spatial.interpolation_alpha([0., 0., -142.], object, eye);
    let far = spatial.interpolation_alpha([300., 0., 0.], object, eye);
    if near >= far || far != 1. {
        return Err(format!("Unexpected projection blend {near}..{far}"));
    }
    let samples = program
        .sample((0u16..65).map(|i| [f32::from(i) / 64. - 0.5, 0.5]))
        .map_err(|e| format!("Manny colors: {e}"))?;
    if samples[0] != samples[64] || samples.iter().all(|c| c == &samples[0]) {
        return Err("Missing variation or incorrect wrap in Manny base color".into());
    }
    eprintln!("Movement material {textures:?} samples={}", samples.len());
    Ok(())
}

/// Measure continuous collision through a tiled surface with a shared triangle hierarchy.
pub fn convex_casts() -> Result<(), String> {
    let mut faces = Vec::new();
    for i in 0..32 {
        for j in 0..32 {
            let x = i as f32 * 10.;
            let y = j as f32 * 10.;
            let a = [x, y, 0.];
            let b = [x + 10., y, 0.];
            let c = [x + 10., y + 10., 0.];
            let d = [x, y + 10., 0.];
            faces.extend([[a, b, c], [a, c, d]]);
        }
    }
    let tree = geometry_core::TMeshAABBTree3::build(&faces);
    let mesh = chaos::FTriangleMeshImplicitObject {
        tree: &tree,
        faces: &faces,
    };
    let base = [
        [-2., -2., 30.],
        [2., -2., 30.],
        [0., 2., 30.],
        [0., 0., 35.],
    ];
    let indices =
        chaos::convex_builder::build(&base).map_err(|e| format!("Benchmark hull: {e}"))?;
    let mut samples = [std::time::Duration::ZERO; 5];
    for sample in &mut samples {
        let start = std::time::Instant::now();
        for i in 0..128 {
            let points = base.map(|[x, y, z]| {
                [
                    x + f64::from(i % 32) * 10. + 5.,
                    y + f64::from(i / 32) * 10. + 5.,
                    z,
                ]
            });
            let query = chaos::FConvexSweep::new(&points, &indices, [0., 0., -1.])
                .map_err(|e| format!("Benchmark cast: {e}"))?;
            let hit = query.cast(&mesh, 60., |_| true).ok_or("Missed tile")?;
            if (hit.distance - 30.).abs() > 1e-6 {
                return Err("Incorrect tile distance".into());
            }
        }
        *sample = start.elapsed();
    }
    samples.sort_unstable();
    eprintln!(
        "Chaos convex sweep median {:?} per cast on {} triangles",
        samples[2] / 128,
        faces.len()
    );
    Ok(())
}

/// Measure held-key evaluation and injected action completion without file or device input.
pub fn enhanced_actions() -> Result<(), String> {
    use enhanced_input::{
        ETriggerEvent, FEnhancedActionKeyMapping, UEnhancedPlayerInput, UInputAction,
        UInputMappingContext,
    };
    let mut context = UInputMappingContext::default();
    for action in 0..32 {
        let name = format!("Axis{action}");
        context.actions.push(UInputAction {
            name: name.clone(),
            package: format!("/Game/{name}"),
            dimensions: 1,
            cumulative: false,
            consume_input: true,
            modifiers: Vec::new(),
            triggers: Vec::new(),
        });
        context.mappings.push(FEnhancedActionKeyMapping {
            key: name,
            action,
            modifiers: Vec::new(),
            triggers: Vec::new(),
        })
    }
    let mut player = UEnhancedPlayerInput::new(context);
    player.input_key("Axis0", [1., 0., 0.]);
    let mut samples = [std::time::Duration::ZERO; 5];
    for sample in &mut samples {
        let mut triggers = 0;
        let start = std::time::Instant::now();
        for i in 0..256 {
            if i % 2 == 0 {
                player
                    .inject_input_for_action("Axis31", [0.75, 0., 0.])
                    .map_err(|e| format!("Benchmark injection: {e}"))?
            }
            player
                .evaluate(1. / 60., |_, action| {
                    triggers += usize::from(action.event == ETriggerEvent::Triggered);
                    Ok(1)
                })
                .map_err(|e| format!("Benchmark input frame {i}: {e}"))?;
        }
        *sample = start.elapsed();
        if triggers != 384 {
            return Err(format!("Expected 384 triggers, received {triggers}"));
        }
    }
    samples.sort_unstable();
    eprintln!(
        "Enhanced input median {:?} per frame across 32 actions",
        samples[2] / 256
    );
    Ok(())
}
