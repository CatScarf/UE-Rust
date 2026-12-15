use chaos::pbd_anim_drive_constraint::FPBDAnimDriveConstraint;
use chaos::pbd_bending_constraints::calc_angle;
use chaos::pbd_collision_spring_constraints::FPBDCollisionSpringConstraints;
use chaos::velocity_field::FVelocityAndPressureField;
use chaos::xpbd_anisotropic_bending_constraints::FXPBDAnisotropicBendingConstraints;
use chaos::xpbd_stretch_bias_element_constraints::FXPBDStretchBiasElementConstraints;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Compute the Euclidean distance between two points.
fn distance(left: [f64; 3], right: [f64; 3]) -> f64 {
    (left[0] - right[0])
        .hypot(left[1] - right[1])
        .hypot(left[2] - right[2])
}

/// Verify anim drive stiffness, damping and property validation.
fn anim_drive() -> Result<(), String> {
    let mut constraint = FPBDAnimDriveConstraint::new(
        0,
        2,
        vec![[1., 0., 0.], [0., 1., 0.]],
        vec![[1., 0., 0.], [0., 0., 0.]],
        0.5,
        0.5,
    )
    .map_err(|error| format!("Build anim drive: {error}"))?;
    let mut positions = vec![[0., 0., 0.], [0., 1., 0.]];
    let previous = positions.clone();
    constraint
        .apply(&mut positions, &previous, &[1., 1.], 0.5)
        .map_err(|error| format!("Apply anim drive: {error}"))?;
    assert!(close(positions[0][0], 0.5, 1e-12));
    assert_eq!(positions[1], [0., 1., 0.]);
    let mut frozen = vec![[0., 0., 0.], [0., 1., 0.]];
    constraint
        .apply(&mut frozen, &previous, &[0., 1.], 0.5)
        .map_err(|error| format!("Apply frozen anim drive: {error}"))?;
    assert_eq!(frozen[0], [0., 0., 0.]);
    assert!(close(constraint.get_stiffness(), 0.5, 1e-12));
    assert!(close(constraint.get_damping(), 0.5, 1e-12));
    constraint
        .set_properties(1., 0.)
        .map_err(|error| format!("Set anim drive: {error}"))?;
    assert!(close(constraint.get_stiffness(), 1., 1e-12));
    assert!(constraint.set_properties(2., 0.).is_err());
    assert!(FPBDAnimDriveConstraint::new(0, 2, vec![[0.; 3]], vec![[0.; 3]], 1., 0.).is_err());
    assert!(
        constraint
            .apply(&mut positions, &previous, &[1., 1.], 0.)
            .is_err()
    );
    assert!(
        constraint
            .apply(&mut positions, &previous, &[1.], 0.1)
            .is_err()
    );
    Ok(())
}

/// Verify aerodynamic force coefficients and acceleration distribution.
fn velocity_field() -> Result<(), String> {
    let mut field = FVelocityAndPressureField::new(0.5, 0.5, 0.1, 0.1, 0., 2., 1.)
        .map_err(|error| format!("Build velocity field: {error}"))?;
    field
        .set_velocity([0., 0., 10.])
        .map_err(|error| format!("Set wind: {error}"))?;
    field
        .set_elements(vec![[0, 1, 2]])
        .map_err(|error| format!("Set wind elements: {error}"))?;
    let positions = vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]];
    let velocities = vec![[0.; 3], [0.; 3], [0.; 3]];
    field
        .update_forces(&positions, &velocities)
        .map_err(|error| format!("Update wind forces: {error}"))?;
    assert!(close(field.get_forces()[0][2], 25., 1e-9));
    assert!(close(field.get_forces()[0][0], 0., 1e-9));
    assert!(field.is_active());
    let mut accelerations = vec![[0.; 3], [0.; 3], [0.; 3]];
    field
        .apply(&positions, &velocities, &[1., 1., 1.], &mut accelerations)
        .map_err(|error| format!("Apply wind: {error}"))?;
    assert!(accelerations.iter().all(|value| close(value[2], 25., 1e-9)));
    assert!(close(field.get_velocity()[2], 10., 1e-12));
    assert!(FVelocityAndPressureField::new(11., 0.5, 0.1, 0.1, 0., 1., 1.).is_err());
    assert!(FVelocityAndPressureField::new(0.5, 0.5, 0.1, 0.1, 0., -1., 1.).is_err());
    assert!(field.set_velocity([f64::NAN, 0., 0.]).is_err());
    assert!(
        field
            .apply(
                &positions[..1],
                &velocities,
                &[1., 1., 1.],
                &mut accelerations
            )
            .is_err()
    );
    Ok(())
}

/// Verify self-collision springs push overlapping cloth triangles apart.
fn collision_springs() -> Result<(), String> {
    let mut constraints =
        FPBDCollisionSpringConstraints::new(0, 6, vec![[0, 1, 2], [3, 4, 5]], 1., 1.)
            .map_err(|error| format!("Build collision springs: {error}"))?;
    let base = vec![
        [0., 0., 0.],
        [1., 0., 0.],
        [0., 1., 0.],
        [0., 0., 0.4],
        [1., 0., 0.4],
        [0., 1., 0.4],
    ];
    let mut positions = base.clone();
    constraints
        .apply(&mut positions, &[1.; 6], 1)
        .map_err(|error| format!("Apply collision springs: {error}"))?;
    let first_centroid = positions[0][2] + positions[1][2] + positions[2][2];
    let second_centroid = positions[3][2] + positions[4][2] + positions[5][2];
    assert!(first_centroid < 0.);
    assert!(second_centroid > 1.2);
    assert_eq!(constraints.get_elements().len(), 2);
    assert_eq!(constraints.get_offset(), 0);
    assert_eq!(constraints.get_num_particles(), 6);
    constraints
        .set_thickness(0.)
        .map_err(|error| format!("Set thickness: {error}"))?;
    let mut unchanged = base.clone();
    constraints
        .apply(&mut unchanged, &[1.; 6], 1)
        .map_err(|error| format!("Apply zero thickness: {error}"))?;
    assert_eq!(unchanged, base);
    let mut disabled =
        FPBDCollisionSpringConstraints::new(0, 6, vec![[0, 1, 2], [3, 4, 5]], 1., 1.)
            .map_err(|error| format!("Build disabled springs: {error}"))?;
    disabled.set_disabled_elements(vec![[0, 1]]);
    let mut unchanged = base.clone();
    disabled
        .apply(&mut unchanged, &[1.; 6], 1)
        .map_err(|error| format!("Apply disabled springs: {error}"))?;
    assert_eq!(unchanged, base);
    disabled
        .set_friction_coefficient(2.)
        .map_err(|error| format!("Set friction: {error}"))?;
    assert!(close(disabled.get_friction_coefficient(), 1., 1e-12));
    disabled
        .set_proximity_stiffness(2.)
        .map_err(|error| format!("Set proximity: {error}"))?;
    disabled.set_rest_positions(base.clone());
    assert_eq!(
        disabled
            .get_rest_positions()
            .ok_or("Missing rest positions")?
            .len(),
        6
    );
    assert!(FPBDCollisionSpringConstraints::new(0, 2, vec![[0, 1, 2]], 1., 1.).is_err());
    Ok(())
}

/// Verify stretch bias edge projections and property clamping.
fn stretch_bias() -> Result<(), String> {
    let mut constraints =
        FXPBDStretchBiasElementConstraints::new(0, 3, vec![[0, 1, 2]], vec![[1., 1., 1.]])
            .map_err(|error| format!("Build stretch bias: {error}"))?;
    constraints
        .set_properties(1., 1., 1., 0., 1., 1.)
        .map_err(|error| format!("Set stretch bias: {error}"))?;
    let mut positions = vec![[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]];
    constraints
        .apply(&mut positions, &[1.; 3], 0.1, 4)
        .map_err(|error| format!("Apply stretch bias: {error}"))?;
    assert!(distance(positions[0], positions[1]) < 2.);
    assert!(distance(positions[1], positions[2]) < 8_f64.sqrt());
    assert!(distance(positions[2], positions[0]) < 2.);
    assert_eq!(constraints.get_constraints().len(), 1);
    assert!(close(constraints.get_warp_weft_scale().0, 1., 1e-12));
    assert!(constraints.get_damping_ratio().abs() < 1e-12);
    let current = positions.clone();
    constraints
        .reset_rest_lengths(&current)
        .map_err(|error| format!("Reset stretch rest: {error}"))?;
    assert!(close(
        constraints.get_rest_stretch_lengths()[0][0],
        distance(current[0], current[1]),
        1e-9
    ));
    assert!(
        constraints
            .set_properties(f64::NAN, 1., 1., 0., 1., 1.)
            .is_err()
    );
    assert!(FXPBDStretchBiasElementConstraints::new(0, 3, vec![[0, 1, 2]], vec![]).is_err());
    assert!(FXPBDStretchBiasElementConstraints::new(0, 2, vec![[0, 1, 2]], vec![[1.; 3]]).is_err());
    Ok(())
}

/// Verify anisotropic bending reduces dihedral error and stores multipliers.
fn anisotropic_bending() -> Result<(), String> {
    let mut constraints =
        FXPBDAnisotropicBendingConstraints::new(0, 4, vec![[0, 1, 2, 3]], vec![0.])
            .map_err(|error| format!("Build anisotropic bending: {error}"))?;
    constraints
        .set_properties(1., 1., 1., 0., 0.)
        .map_err(|error| format!("Set anisotropic bending: {error}"))?;
    constraints
        .set_warp_weft_bias_base_multipliers(vec![[1., 0., 0.]])
        .map_err(|error| format!("Set anisotropic multipliers: {error}"))?;
    assert_eq!(
        constraints.get_warp_weft_bias_base_multipliers()[0],
        [1., 0., 0.]
    );
    let mut positions = vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    constraints
        .apply(&mut positions, &[1.; 4], 0.1, 4)
        .map_err(|error| format!("Apply anisotropic bending: {error}"))?;
    let angle = calc_angle(positions[0], positions[1], positions[2], positions[3]);
    assert!(angle.is_finite());
    assert!(angle < std::f64::consts::FRAC_PI_2);
    assert_eq!(constraints.get_constraints().len(), 1);
    assert!(constraints.get_damping_ratio().abs() < 1e-12);
    assert!(close(constraints.get_buckling_ratio(), 0., 1e-12));
    constraints
        .reset_rest_lengths(&positions)
        .map_err(|error| format!("Reset anisotropic rest: {error}"))?;
    assert!(close(constraints.get_rest_angles()[0], angle, 1e-9));
    assert!(
        constraints
            .set_warp_weft_bias_base_multipliers(vec![])
            .is_err()
    );
    assert!(FXPBDAnisotropicBendingConstraints::new(0, 4, vec![[0, 1, 2, 3]], vec![]).is_err());
    assert!(FXPBDAnisotropicBendingConstraints::new(0, 3, vec![[0, 1, 2, 3]], vec![0.]).is_err());
    Ok(())
}

/// Run all advanced cloth and aerodynamics unit checks.
pub fn run() -> Result<(), String> {
    anim_drive().map_err(|error| format!("Anim drive: {error}"))?;
    velocity_field().map_err(|error| format!("Velocity field: {error}"))?;
    collision_springs().map_err(|error| format!("Collision springs: {error}"))?;
    stretch_bias().map_err(|error| format!("Stretch bias: {error}"))?;
    anisotropic_bending().map_err(|error| format!("Anisotropic bending: {error}"))?;
    Ok(())
}
