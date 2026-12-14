use ue_core::{FIntPoint, FIntRect};
use ue_engine::{FSceneView, UWorld};
use ue_launch::FLocalPlayer;

/// Drive short and sustained clicks through the generated controller and game projection.
pub fn run(world: &UWorld, player: &mut FLocalPlayer<'_>) -> Result<(), String> {
    detour().map_err(|e| format!("Detour: {e}"))?;
    if !player.show_cursor() {
        return Err("Expected visible game cursor".into());
    }
    let bounds = FIntRect {
        min: FIntPoint { x: 0, y: 0 },
        max: FIntPoint { x: 1280, y: 720 },
    };
    let mut view = FSceneView::orbit(bounds, 0., 0., 1.);
    let mut clicks = 0;
    let mut held = 0;
    let mut live_frames = 0;
    let mut age = None;
    let mut start = player.movement_state().0.position;
    let mut goal = None;
    let mut elapsed = std::time::Duration::ZERO;
    for frame in 0..180 {
        match frame {
            10 | 100 => {
                let x = if frame == 10 { 850 } else { 430 };
                player.pointer(FIntPoint { x, y: 360 });
                player.keyboard(1, true);
                start = player.movement_state().0.position;
            }
            13 | 165 => player.keyboard(1, false),
            _ => {}
        }
        let now = std::time::Instant::now();
        let pose = player
            .tick_delta(world, 1. / 60.)
            .map_err(|e| format!("Frame {frame}: {e}"))?;
        view.perspective(pose, player.camera_zoom());
        player.set_view(&view);
        elapsed += now.elapsed();
        let destination = player.path.destination;
        let native = player.controller_state();
        if frame == 13 {
            goal = destination;
            eprintln!(
                "TopDown start={start:?} goal={goal:?} pose={:?}",
                pose.cam_rotation
            );
        }
        for effect in &native.systems {
            clicks += 1;
            eprintln!("TopDown {} {:?}", effect.system, effect.location);
            if Some(effect.location) != goal {
                return Err("Click and effect locations diverged".into());
            }
        }
        for particle in player.effects.particles() {
            if particle.count != 1
                || Some(particle.transform.translation) != goal
                || age.is_some_and(|old| old >= particle.normalized_age)
            {
                return Err(format!(
                    "Invalid burst {} at {:?}",
                    particle.mesh, particle.transform.translation
                ));
            }
            if live_frames == 0 {
                eprintln!(
                    "TopDown Niagara mesh={} count={}",
                    particle.mesh, particle.count
                )
            }
            live_frames += 1;
            age = Some(particle.normalized_age);
        }
        let (movement, _, calls) = player.movement_state();
        if frame == 99 {
            let target = goal.ok_or("No click destination")?;
            let distance =
                (target[0] - movement.position[0]).hypot(target[1] - movement.position[1]);
            if distance > movement.radius + 1. {
                return Err(format!(
                    "Distance to click {distance}, at {:?}",
                    movement.position
                ));
            }
        }
        if (110..165).contains(&frame) && calls > 0 && movement.position[1] < start[1] {
            held += 1
        }
    }
    eprintln!(
        "TopDown clicks={clicks} held={held} tick={:?}",
        elapsed / 180
    );
    eprintln!("TopDown live frames={live_frames}");
    if live_frames != 42 || player.effects.component_count() != 0 {
        return Err(format!("Burst lifetime {live_frames} frames"));
    }
    if clicks != 1 || held == 0 {
        return Err("Short click or sustained follow failed".into());
    }
    Ok(())
}

/// Check that a blocking wall produces intermediate points and a reachable final segment.
fn detour() -> Result<(), String> {
    use ue_engine::{body::UBodySetup, box_elem::FKBoxElem, mesh};
    let mut world = ue_engine::UWorld::default();
    let mut components = Vec::new();
    let rotation = ue_core::transform::FQuat::from_rotator([0.; 3]);
    let pose = ue_core::transform::FTransform {
        rotation,
        translation: [0.; 3],
        scale: [1.; 3],
    };
    for (center, dimensions) in [
        ([0., 0., -10.], [1200., 1200., 20.]),
        ([0., 0., 100.], [90., 200., 200.]),
    ] {
        let body = UBodySetup {
            hulls: vec![
                FKBoxElem {
                    center,
                    dimensions,
                    rotation,
                }
                .hull(),
            ],
            ..Default::default()
        };
        world.spawn_box(
            "Obstacle",
            center.map(|v| v as f32),
            dimensions.map(|v| v as f32),
        );
        components.push(
            mesh::FStaticMeshInstance::build("Step".into(), &body, pose)
                .map_err(|e| format!("Build obstacle at {center:?}: {e}"))?,
        );
    }
    world.geometry = Some(mesh::FStaticMeshScene {
        mode: mesh::EMeshView::Collision,
        components,
        unresolved: Vec::new(),
    });
    let mut character = ue_engine::character::ACharacter::default();
    let mut movement = ue_engine::character_movement::UCharacterMovementComponent::default();
    use ue_launch::navigation::{EPathFollowingResult, UPathFollowingComponent};
    movement.position = [-250., 0., movement.half_height + 2.15];
    let mut path = UPathFollowingComponent::default();
    path.request([250., 0., 0.])
        .map_err(|e| format!("Wall path: {e}"))?;
    let mut widest = 0_f64;
    let before = std::time::Instant::now();
    for _ in 0..240 {
        path.tick(&world, &mut character.pawn, &mut movement, 1. / 60.);
        movement.tick_component(&world, &mut character, 1. / 60.);
        widest = widest.max(movement.position[1].abs());
        if path.destination.is_none() {
            break;
        }
    }
    eprintln!("TopDown detour={widest:.1} time={:?}", before.elapsed());
    if path.result != EPathFollowingResult::Success || widest < 100. + movement.radius {
        return Err(format!(
            "Wall path {:?} position {:?} offset {widest}",
            path.result, movement.position
        ));
    }
    Ok(())
}
