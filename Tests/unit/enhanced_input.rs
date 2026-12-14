use enhanced_input as input;

/// Exercise a held directional pair and its release without a window or external assets.
pub fn run() -> Result<(), String> {
    use input::ETriggerEvent::{Completed, Started, Triggered};
    let mut context = input::UInputMappingContext::default();
    context.actions.push(input::UInputAction {
        name: "Move".into(),
        package: "/Game/Move".into(),
        dimensions: 2,
        cumulative: false,
        consume_input: true,
        modifiers: vec![],
        triggers: vec![],
    });
    for (key, modifiers) in [
        ("Mouse2D", vec![]),
        ("MouseScrollDown", vec![]),
        ("LeftShift", vec![]),
        ("W", vec![input::UInputModifier::SwizzleAxis([1, 0, 2])]),
        ("A", vec![input::UInputModifier::Negate([true; 3])]),
    ] {
        context.mappings.push(input::FEnhancedActionKeyMapping {
            key: key.into(),
            action: 0,
            modifiers,
            triggers: vec![],
        });
    }
    let mut player = input::UEnhancedPlayerInput::new(Default::default());
    assert!(!player.input_key("W", [1., 0., 0.]));
    player.rebuild_control_mappings(context);
    let mut held = false;
    player
        .evaluate(0., |_, event| {
            held |= event.event == Triggered && event.value == [0., 1., 0.];
            Ok(1)
        })
        .map_err(|e| format!("Delayed key mapping: {e}"))?;
    assert!(held);
    player.input_key("W", [0.; 3]);
    player
        .evaluate(0., |_, _| Ok(0))
        .map_err(|e| format!("Release rebound key: {e}"))?;
    let mut events = Vec::new();
    for (key, value) in [("W", 1.), ("A", 1.), ("W", 0.), ("A", 0.)] {
        assert!(player.input_key(key, [value, 0., 0.]));
        player
            .evaluate(0.125, |_, instance| {
                events.push((instance.event, instance.value, instance.elapsed));
                Ok(1)
            })
            .map_err(|e| format!("Evaluate {key}: {e}"))?;
    }
    assert_eq!(
        events,
        [
            (Started, [0., 1., 0.], 0.125),
            (Triggered, [0., 1., 0.], 0.125),
            (Triggered, [-1., 1., 0.], 0.25),
            (Triggered, [-1., 0., 0.], 0.375),
            (Completed, [0.; 3], 0.375)
        ]
    );
    for delta in [[0.1, 0.25, 0.], [0.4, -0.5, 0.]] {
        assert!(player.input_key("Mouse2D", delta));
    }
    events.clear();
    for _ in 0..2 {
        player
            .evaluate(0.125, |_, instance| {
                events.push((instance.event, instance.value, instance.elapsed));
                Ok(1)
            })
            .map_err(|e| format!("Mouse frame: {e}"))?;
    }
    assert_eq!(events[1].1, [0.5, -0.25, 0.]);
    assert_eq!(events[2].0, Completed);
    let key = input_core::FInputKeyManager::key_from_codes;
    assert_eq!(key(49), Some("One"));
    assert_eq!(key(97), Some("NumPadOne"));
    assert_eq!(key(163), Some("RightControl"));
    assert!(player.input_key(key(160).ok_or("Missing left shift")?, [1., 0., 0.]));
    player.flush_pressed_keys();
    assert!(player.input_key("MouseWheelAxis", [-1., 0., 0.]));
    events.clear();
    for _ in 0..2 {
        player
            .evaluate(0.01, |_, instance| {
                events.push((instance.event, instance.value, instance.elapsed));
                Ok(1)
            })
            .map_err(|e| format!("Wheel pulse: {e}"))?;
    }
    assert_eq!(events.last().map(|e| e.0), Some(Completed));
    let world = ue_engine::UWorld::default();
    let mut character = ue_engine::character::ACharacter::default();
    let mut movement = ue_engine::character_movement::UCharacterMovementComponent::default();
    character.pawn.add_movement_input([1., 0., 0.], 1., false);
    movement.tick_component(&world, &mut character, 1. / 60.);
    assert!(movement.velocity[0] > 0. && movement.position[0] > 0. && character.falling);
    assert_eq!(character.pawn.control_input_vector, [0.; 3]);
    character.jump_max_count = 2;
    character.jump_max_hold_time = 0.075;
    movement.apply_gravity_while_jumping = false;
    character.jump();
    movement.tick_component(&world, &mut character, 0.05);
    assert_eq!(character.jump_current_count, 2);
    assert_eq!(movement.velocity[2], movement.jump_z_velocity);
    movement.tick_component(&world, &mut character, 0.05);
    assert!((movement.velocity[2] - movement.jump_z_velocity + 24.5).abs() < 1e-4);
    assert!(!character.can_jump() && !character.was_jumping);
    stairs().map_err(|e| format!("Walk stairs: {e}"))?;
    Ok(())
}

/// Walk across a low step and stop at a wall higher than the allowed rise.
fn stairs() -> Result<(), String> {
    use ue_engine::{body::UBodySetup, box_elem::FKBoxElem, mesh};
    let mut world = ue_engine::UWorld::default();
    let mut components = Vec::new();
    let rotation = ue_core::transform::FQuat::from_rotator([0.; 3]);
    let pose = ue_core::transform::FTransform {
        rotation,
        translation: [0.; 3],
        scale: [1.; 3],
    };
    for (x, width, height) in [
        (0., 1000., 0.),
        (100., 120., 30.),
        (330., 60., 100.),
        (-250., 120., 140.),
    ] {
        let center = [x, 0., height - 10.];
        let dimensions = [width, 200., 20.];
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
            "Step",
            center.map(|v| v as f32),
            dimensions.map(|v| v as f32),
        );
        components.push(
            mesh::FStaticMeshInstance::build("Step".into(), &body, pose)
                .map_err(|e| format!("Build step at {x}: {e}"))?,
        );
    }
    world.geometry = Some(mesh::FStaticMeshScene {
        mode: mesh::EMeshView::Collision,
        components,
        unresolved: Vec::new(),
    });
    let mut character = ue_engine::character::ACharacter::default();
    let mut movement = ue_engine::character_movement::UCharacterMovementComponent::default();
    movement.position = [-50., 0., movement.half_height + 2.15];
    movement.can_crouch = true;
    character.can_ever_crouch = true;
    character.crouch(true);
    movement.tick_component(&world, &mut character, 1. / 60.);
    assert!(character.is_crouched && !character.can_jump());
    assert_eq!(character.eye_height(movement.crouched_half_height), 32.);
    movement.position[0] = -250.;
    character.crouch(false);
    movement.tick_component(&world, &mut character, 1. / 60.);
    assert!(character.is_crouched);
    movement.position[0] = -50.;
    movement.tick_component(&world, &mut character, 1. / 60.);
    assert!(!character.is_crouched);
    assert!((movement.position[2] - 90.15).abs() < 1e-5);
    let mut peak = 0_f64;
    for _ in 0..60 {
        character.pawn.add_movement_input([1., 0., 0.], 1., false);
        movement.tick_component(&world, &mut character, 1. / 60.);
        peak = peak.max(movement.position[2]);
        assert!(
            !character.falling,
            "Lost support at {:?}",
            movement.position
        );
    }
    assert!(
        (peak - movement.half_height - 32.15).abs() < 0.3,
        "Peak {peak}"
    );
    assert!(
        (movement.position[0] - 266.).abs() < 0.1,
        "{:?}",
        movement.position
    );
    Ok(())
}
