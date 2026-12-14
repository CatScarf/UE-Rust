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
    let begin = std::time::Instant::now();
    let mut landings = 0;
    let mut callbacks = 0;
    let mut peak = player.movement_state().0.position[2];
    let mut ground = None;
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
        player
            .tick_delta(world, 1. / 60.)
            .map_err(|e| format!("Player frame {i}: {e}"))?;
        let (movement, character, dispatched) = player.movement_state();
        callbacks += dispatched;
        if falling && !character.falling {
            landings += 1
        }
        peak = peak.max(movement.position[2]);
    }
    let movement = player.movement_state().0;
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
