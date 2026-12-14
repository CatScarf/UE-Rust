use enhanced_input::{
    UEnhancedInputActionDelegateBinding, UEnhancedInputLocalPlayerSubsystem, UEnhancedPlayerInput,
};
use ue_engine::{
    character::ACharacter, character_movement::UCharacterMovementComponent,
    game_mode_base::AGameModeBase,
};

/// Exercise a configured local player's callbacks and scene collision without a window or GPU.
pub fn run(world: &ue_engine::UWorld, project: &std::path::Path) -> Result<(), String> {
    let Some(partition) = &world.partition else {
        return Ok(());
    };
    let Some(start) = partition.capsules.first() else {
        return Ok(());
    };
    let root = project.parent().ok_or("Missing project directory")?;
    let Some(config) =
        ue_core::config::FConfigFile::optional(&root.join("Config/DefaultEngine.ini"))
            .map_err(|e| format!("Movement config: {e}"))?
    else {
        return Ok(());
    };
    let content = root.join("Content");
    let game = match AGameModeBase::for_world(&content, &config, world) {
        Ok(game) => game,
        Err(e) => {
            eprintln!("Skipping character benchmark: {e}");
            return Ok(());
        }
    };
    let (controller, table, index) = game
        .player_controller_class
        .load(&content)
        .map_err(|e| format!("Controller: {e}"))?;
    let context = UEnhancedInputLocalPlayerSubsystem::startup(&content, &controller, &table, index)
        .map_err(|e| format!("Begin play: {e}"))?;
    let mut input = UEnhancedPlayerInput::new(context);
    let (bytes, package, owner) = game
        .default_pawn_class
        .load(&content)
        .map_err(|e| format!("Character: {e}"))?;
    let delegates = UEnhancedInputActionDelegateBinding::load(&bytes, &package)
        .map_err(|e| format!("Delegates: {e}"))?;
    let binding = delegates
        .iter()
        .find(|b| b.owner == owner)
        .ok_or("No pawn input")?;
    let mut component = binding
        .bind(&bytes, &package)
        .map_err(|e| format!("Bind pawn: {e}"))?;
    let mut character = ACharacter::from_class(&bytes, &package, owner)
        .map_err(|e| format!("Benchmark character defaults: {e}"))?;
    character.pawn.local_player = true;
    let mut movement = UCharacterMovementComponent::load(&bytes, &package, owner)
        .map_err(|e| format!("Movement settings: {e}"))?;
    character.can_ever_crouch = movement.can_crouch;
    movement.gravity_z = world
        .settings
        .gravity_z(&config)
        .map_err(|e| format!("Benchmark gravity: {e}"))?;
    movement.position = partition.transforms[start.owner].translation;
    let begin = std::time::Instant::now();
    let mut landings = 0;
    let mut callbacks = 0;
    let mut peak = movement.position[2];
    let mut ground = None;
    for i in 0..240 {
        match i {
            60 => {
                ground = Some(movement.position[2]);
                input.input_key("SpaceBar", [1., 0., 0.]);
            }
            61 => {
                input.input_key("SpaceBar", [0.; 3]);
            }
            120 => {
                input.input_key("W", [1., 0., 0.]);
            }
            220 => {
                input.input_key("W", [0.; 3]);
            }
            _ => {}
        }
        callbacks += input
            .tick(1. / 60., &mut component, &mut character)
            .map_err(|e| format!("Player frame {i}: {e}"))?;
        let falling = character.falling;
        movement.tick_component(world, &mut character, 1. / 60.);
        if falling && !character.falling {
            landings += 1
        }
        peak = peak.max(movement.position[2]);
    }
    eprintln!(
        "Movement per frame {:?}, callbacks={callbacks} landings={landings} ground={ground:?} peak={peak:.2} end={:?}",
        begin.elapsed() / 240,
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
