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
    let mut player = input::UEnhancedPlayerInput::new(context);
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
    Ok(())
}
