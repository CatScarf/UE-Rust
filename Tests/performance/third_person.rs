use ue_engine::UWorld;
use ue_launch::FLocalPlayer;

/// Exercise a template pawn using camera-relative input, jumping and a collision-tested follow arm.
pub fn run(world: &UWorld, player: &mut FLocalPlayer<'_>) -> Result<(), String> {
    let mut jumping = false;
    let mut landed = false;
    let mut turning = false;
    let mut distance = 0.;
    let mut previous: Option<[f64; 3]> = None;
    let mut elapsed = std::time::Duration::ZERO;
    for frame in 0..180 {
        match frame {
            30 => player.keyboard(68, true),
            60 => player.keyboard(32, true),
            61 => player.keyboard(32, false),
            100 => player.keyboard(68, false),
            110 => player.keyboard(87, true),
            160 => player.keyboard(87, false),
            _ => {}
        }
        let start = std::time::Instant::now();
        let pose = player
            .tick_delta(world, 1. / 60.)
            .map_err(|e| format!("Frame {frame}: {e}"))?;
        elapsed += start.elapsed();
        let arm = player.spring_arm().ok_or("No camera boom")?;
        let (movement, character, _) = player.movement_state();
        let yaw = f64::from(pose.cam_rotation[1]);
        let span = pose
            .cam_position
            .iter()
            .zip(arm.arm_origin)
            .map(|(x, y)| (f64::from(*x) - y).powi(2))
            .sum::<f64>()
            .sqrt();
        if !span.is_finite()
            || span > arm.target_arm_length + 0.01
            || (!arm.collision_fix_applied && (span - arm.target_arm_length).abs() > 0.01)
        {
            return Err(format!("Invalid boom {span}"));
        }
        if frame >= 60 {
            jumping |= character.falling;
            landed |= jumping && !character.falling
        }
        if let Some(last) = previous {
            let delta: [f64; 3] = std::array::from_fn(|i| movement.position[i] - last[i]);
            distance += delta[0].hypot(delta[1]);
        }
        previous = Some(movement.position);
        turning |= (character.yaw - yaw).to_radians().sin().abs() > 0.8;
        if frame == 25 {
            let mut probe = arm.clone();
            let pawn = ue_core::transform::FTransform {
                rotation: ue_core::transform::FQuat::from_rotator([0., character.yaw, 0.]),
                translation: movement.position,
                scale: [1.; 3],
            };
            let blocked = probe
                .view(world, pawn, [89., yaw, 0.], 1. / 60.)
                .map_err(|e| format!("Floor sweep: {e}"))?;
            let shortened = probe.arm_origin[2] - f64::from(blocked.cam_position[2]);
            if !probe.collision_fix_applied
                || shortened <= 0.
                || shortened >= probe.target_arm_length
            {
                return Err(format!("Camera failed to retract: {shortened}"));
            }
            let free = probe
                .view(world, pawn, [0., yaw, 0.], 1. / 60.)
                .map_err(|e| format!("Recover camera: {e}"))?;
            if probe.collision_fix_applied || free.cam_position != pose.cam_position {
                return Err(format!(
                    "Camera failed to recover: {:?} vs {:?}",
                    free.cam_position, pose.cam_position
                ));
            }
            eprintln!("ThirdPerson collision={shortened:.3} restored={span:.3}");
        }
        if frame == 45 {
            let mut camera =
                ue_engine::FSceneView::orbit(slate_core::Rect::new(0, 0, 640, 360), 0., 0., 1.);
            camera.perspective(pose, player.camera_zoom());
            let mesh = player
                .draw_character(world, &camera)
                .map_err(|e| format!("Third-person mesh: {e}"))?
                .ok_or("Missing third-person geometry")?;
            if mesh.sections.is_empty() || mesh.sections.iter().any(|s| s.texture.is_none()) {
                return Err("Unbound third-person material".into());
            }
            eprintln!(
                "ThirdPerson boom={span:.2} vertices={} triangles={}",
                mesh.vertices.len(),
                mesh.indices.len() / 3
            );
        }
    }
    eprintln!(
        "ThirdPerson distance={distance:.2} turn={turning} jump={jumping} land={landed} tick={:?}",
        elapsed / 180
    );
    if !turning || !landed || distance <= 0. {
        return Err("Incomplete third-person movement".into());
    }
    Ok(())
}
