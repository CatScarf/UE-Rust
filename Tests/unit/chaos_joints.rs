use chaos::FCollisionShape;
use chaos::particle_handle::FPBDRigidParticles;
use chaos::pbd_joint_constraints::{EJointMotionType, FPBDJointConstraints, FPBDJointSettings};
use chaos::pbd_joint_solver_gauss_seidel::FPBDJointSolver;
use ue_core::transform::FQuat;

/// Build joint settings and apply caller-provided overrides.
fn joint_settings(edit: impl FnOnce(&mut FPBDJointSettings)) -> FPBDJointSettings {
    let mut settings = FPBDJointSettings::default();
    edit(&mut settings);
    settings
}
/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Build the identity quaternion.
fn identity() -> FQuat {
    FQuat([0., 0., 0., 1.])
}

/// Build a unit quaternion rotating around a unit axis.
fn axis_rotation(axis: [f64; 3], angle: f64) -> FQuat {
    let half = angle * 0.5;
    let sine = half.sin();
    FQuat([axis[0] * sine, axis[1] * sine, axis[2] * sine, half.cos()])
}

/// Create a two-particle dynamic pair at the supplied positions.
fn dynamic_pair(positions: ([f64; 3], [f64; 3])) -> Result<FPBDRigidParticles, String> {
    let shape =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build joint sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    particles
        .add_dynamic(shape.clone(), 1., positions.0, identity())
        .map_err(|error| format!("Add joint particle: {error}"))?;
    particles
        .add_dynamic(shape, 1., positions.1, identity())
        .map_err(|error| format!("Add joint particle: {error}"))?;
    Ok(particles)
}

/// Create a static parent and a dynamic child at the supplied positions.
fn static_pair(positions: ([f64; 3], [f64; 3])) -> Result<FPBDRigidParticles, String> {
    let shape = FCollisionShape::sphere(0.5)
        .map_err(|error| format!("Build static joint sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    particles
        .add_static(shape.clone(), positions.0, identity())
        .map_err(|error| format!("Add static joint particle: {error}"))?;
    particles
        .add_dynamic(shape, 1., positions.1, identity())
        .map_err(|error| format!("Add dynamic joint particle: {error}"))?;
    Ok(particles)
}

/// Verify locked linear joints, static parents and parent mass scaling.
fn locked_linear_contacts() -> Result<(), String> {
    let mut particles = dynamic_pair(([0., 0., 0.], [2., 0., 0.]))?;
    let settings = joint_settings(|settings| {
        settings.angular_motion_types = [EJointMotionType::Free; 3];
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings.clone())
        .map_err(|error| format!("Add locked joint: {error}"))?;
    let mut solver = FPBDJointSolver::new(4).map_err(|error| format!("Build solver: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 1. / 60.)
        .map_err(|error| format!("Solve locked joint: {error}"))?;
    let first = particles.get(0).ok_or("Missing joint particle")?;
    let second = particles.get(1).ok_or("Missing joint particle")?;
    assert!(close(first.position[0], 1., 1e-9));
    assert!(close(second.position[0], 1., 1e-9));
    assert!(close(first.position[1], 0., 1e-9));
    assert_eq!(first.rotation.0, identity().0);
    assert_eq!(second.rotation.0, identity().0);

    let mut particles = static_pair(([2., 0., 0.], [0., 0., 0.]))?;
    let settings = joint_settings(|settings| {
        settings.angular_motion_types = [EJointMotionType::Free; 3];
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings.clone())
        .map_err(|error| format!("Add static joint: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 1. / 60.)
        .map_err(|error| format!("Solve static joint: {error}"))?;
    let parent = particles.get(0).ok_or("Missing static joint parent")?;
    let child = particles.get(1).ok_or("Missing static joint child")?;
    assert_eq!(parent.position, [2., 0., 0.]);
    assert!(close(child.position[0], 2., 1e-9));

    let mut particles = dynamic_pair(([0., 0., 0.], [2., 0., 0.]))?;
    let settings = joint_settings(|settings| {
        settings.angular_motion_types = [EJointMotionType::Free; 3];
        settings.parent_inv_mass_scale = 0.;
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings)
        .map_err(|error| format!("Add scaled joint: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 1. / 60.)
        .map_err(|error| format!("Solve scaled joint: {error}"))?;
    let child = particles.get(0).ok_or("Missing scaled child")?;
    let parent = particles.get(1).ok_or("Missing scaled parent")?;
    assert!(close(child.position[0], 2., 1e-9));
    assert!(close(parent.position[0], 2., 1e-9));
    Ok(())
}

/// Verify linear limits and linear positional drives.
fn linear_limits_and_drives() -> Result<(), String> {
    let mut particles = dynamic_pair(([0., 0., 0.], [3., 0., 0.]))?;
    let settings = joint_settings(|settings| {
        settings.angular_motion_types = [EJointMotionType::Free; 3];
        settings.linear_motion_types = [EJointMotionType::Limited; 3];
        settings.linear_limit = 1.;
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings)
        .map_err(|error| format!("Add limited joint: {error}"))?;
    let mut solver = FPBDJointSolver::new(4).map_err(|error| format!("Build solver: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 1. / 60.)
        .map_err(|error| format!("Solve limited joint: {error}"))?;
    let first = particles.get(0).ok_or("Missing limited particle")?;
    let second = particles.get(1).ok_or("Missing limited particle")?;
    assert!(close(first.position[0], 1., 1e-9));
    assert!(close(second.position[0], 2., 1e-9));
    assert!(close(second.position[0] - first.position[0], 1., 1e-9));

    let mut particles = dynamic_pair(([0., 0., 0.], [2., 0., 0.]))?;
    let settings = joint_settings(|settings| {
        settings.angular_motion_types = [EJointMotionType::Free; 3];
        settings.linear_motion_types = [EJointMotionType::Free; 3];
        settings.linear_position_drive_enabled = [true, false, false];
        settings.linear_drive_position_target = [1., 0., 0.];
        settings.linear_drive_stiffness = [1., 0., 0.];
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings)
        .map_err(|error| format!("Add driven joint: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 1. / 60.)
        .map_err(|error| format!("Solve driven joint: {error}"))?;
    let first = particles.get(0).ok_or("Missing driven particle")?;
    let second = particles.get(1).ok_or("Missing driven particle")?;
    assert!(close(second.position[0] - first.position[0], 1., 1e-9));
    Ok(())
}

/// Verify angular locks, twist and swing limits plus angular drives.
fn angular_limits_and_drives() -> Result<(), String> {
    let mut solver = FPBDJointSolver::new(4).map_err(|error| format!("Build solver: {error}"))?;

    let mut particles = static_pair(([0., 0., 0.], [0., 0., 0.]))?;
    if let Some(child) = particles.get_mut(1) {
        child.rotation = axis_rotation([1., 0., 0.], std::f64::consts::FRAC_PI_2);
    }
    let settings = joint_settings(|settings| {
        settings.linear_motion_types = [EJointMotionType::Free; 3];
        settings.angular_motion_types = [
            EJointMotionType::Locked,
            EJointMotionType::Free,
            EJointMotionType::Free,
        ];
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings)
        .map_err(|error| format!("Add twist locked joint: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 1. / 60.)
        .map_err(|error| format!("Solve twist locked joint: {error}"))?;
    let child = particles.get(1).ok_or("Missing twist child")?;
    assert!(close(child.rotation.0[0], 0., 1e-6));
    assert!(close(child.rotation.0[3].abs(), 1., 1e-6));

    let mut particles = static_pair(([0., 0., 0.], [0., 0., 0.]))?;
    if let Some(child) = particles.get_mut(1) {
        child.rotation = axis_rotation([1., 0., 0.], 1.5);
    }
    let settings = joint_settings(|settings| {
        settings.linear_motion_types = [EJointMotionType::Free; 3];
        settings.angular_motion_types = [
            EJointMotionType::Limited,
            EJointMotionType::Free,
            EJointMotionType::Free,
        ];
        settings.angular_limits = [0.5, 0., 0.];
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings)
        .map_err(|error| format!("Add twist limited joint: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 1. / 60.)
        .map_err(|error| format!("Solve twist limited joint: {error}"))?;
    let child = particles.get(1).ok_or("Missing limited twist child")?;
    assert!(close(child.rotation.0[0], (0.25_f64).sin(), 1e-6));
    assert!(close(child.rotation.0[3], (0.25_f64).cos(), 1e-6));

    let mut particles = static_pair(([0., 0., 0.], [0., 0., 0.]))?;
    if let Some(child) = particles.get_mut(1) {
        child.rotation = axis_rotation([0., 1., 0.], 1.0);
    }
    let settings = joint_settings(|settings| {
        settings.linear_motion_types = [EJointMotionType::Free; 3];
        settings.angular_motion_types = [
            EJointMotionType::Free,
            EJointMotionType::Limited,
            EJointMotionType::Free,
        ];
        settings.angular_limits = [0., 0.3, 0.];
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings)
        .map_err(|error| format!("Add swing limited joint: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 1. / 60.)
        .map_err(|error| format!("Solve swing limited joint: {error}"))?;
    let child = particles.get(1).ok_or("Missing limited swing child")?;
    assert!(close(child.rotation.0[1], (0.15_f64).sin(), 1e-6));
    assert!(close(child.rotation.0[3], (0.15_f64).cos(), 1e-6));

    let mut particles = static_pair(([0., 0., 0.], [0., 0., 0.]))?;
    if let Some(child) = particles.get_mut(1) {
        child.rotation = axis_rotation([1., 0., 0.], 1.0);
    }
    let settings = joint_settings(|settings| {
        settings.linear_motion_types = [EJointMotionType::Free; 3];
        settings.angular_motion_types = [EJointMotionType::Free; 3];
        settings.angular_slerp_position_drive_enabled = true;
        settings.angular_drive_stiffness = [1., 1., 1.];
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings)
        .map_err(|error| format!("Add angular drive joint: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 1. / 60.)
        .map_err(|error| format!("Solve angular drive joint: {error}"))?;
    let child = particles.get(1).ok_or("Missing driven angular child")?;
    assert!(close(child.rotation.0[0], 0., 1e-6));
    assert!(close(child.rotation.0[3].abs(), 1., 1e-6));
    Ok(())
}

/// Verify breakable joints stop solving after exceeding their force threshold.
fn breakable_joints() -> Result<(), String> {
    let mut particles = dynamic_pair(([0., 0., 0.], [2., 0., 0.]))?;
    let settings = joint_settings(|settings| {
        settings.angular_motion_types = [EJointMotionType::Free; 3];
        settings.linear_break_force = 1.;
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings)
        .map_err(|error| format!("Add breakable joint: {error}"))?;
    let mut solver = FPBDJointSolver::new(1).map_err(|error| format!("Build solver: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 0.01)
        .map_err(|error| format!("Solve breakable joint: {error}"))?;
    assert!(
        constraints
            .get_constraint(0)
            .ok_or("Missing breakable joint")?
            .state
            .broken
    );
    let first_position = particles.get(0).ok_or("Missing broken particle")?.position;
    let second_position = particles.get(1).ok_or("Missing broken particle")?.position;
    solver
        .apply_constraints(&mut particles, &mut constraints, 0.01)
        .map_err(|error| format!("Solve broken joint: {error}"))?;
    assert_eq!(
        particles.get(0).ok_or("Missing broken particle")?.position,
        first_position
    );
    assert_eq!(
        particles.get(1).ok_or("Missing broken particle")?.position,
        second_position
    );
    Ok(())
}

/// Verify Gauss-Seidel convergence across a chain and argument validation.
fn convergence_and_validation() -> Result<(), String> {
    let shape =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build chain sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    for position in [[0., 0., 0.], [2., 0., 0.], [4., 0., 0.]] {
        particles
            .add_dynamic(shape.clone(), 1., position, identity())
            .map_err(|error| format!("Add chain particle: {error}"))?;
    }
    let settings = joint_settings(|settings| {
        settings.angular_motion_types = [EJointMotionType::Free; 3];
    });
    let mut constraints = FPBDJointConstraints::new();
    constraints
        .add_constraint(0, 1, settings.clone())
        .map_err(|error| format!("Add chain joint: {error}"))?;
    constraints
        .add_constraint(1, 2, settings)
        .map_err(|error| format!("Add chain joint: {error}"))?;
    let mut solver = FPBDJointSolver::new(12).map_err(|error| format!("Build solver: {error}"))?;
    solver
        .apply_constraints(&mut particles, &mut constraints, 1. / 60.)
        .map_err(|error| format!("Solve chain: {error}"))?;
    let first = particles.get(0).ok_or("Missing chain particle")?;
    let second = particles.get(1).ok_or("Missing chain particle")?;
    let third = particles.get(2).ok_or("Missing chain particle")?;
    let spread = third.position[0] - first.position[0];
    assert!(spread.abs() < 1e-3);
    assert!(close(
        (first.position[0] + second.position[0] + third.position[0]) / 3.,
        2.,
        1e-3
    ));

    assert!(FPBDJointSolver::new(0).is_err());
    assert!(FPBDJointSolver::new(2).is_ok());
    let mut missing = FPBDRigidParticles::new();
    let valid_shape =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build sphere: {error}"))?;
    missing
        .add_dynamic(valid_shape, 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add particle: {error}"))?;
    let mut invalid_constraints = FPBDJointConstraints::new();
    invalid_constraints
        .add_constraint(0, 1, FPBDJointSettings::default())
        .map_err(|error| format!("Add missing joint: {error}"))?;
    let mut solver = FPBDJointSolver::default();
    assert!(
        solver
            .apply_constraints(&mut missing, &mut invalid_constraints, 1. / 60.)
            .is_err()
    );
    assert!(
        solver
            .apply_constraints(&mut missing, &mut invalid_constraints, 0.)
            .is_err()
    );
    let bad_settings = joint_settings(|settings| {
        settings.connector_transforms[0].translation = [f64::NAN, 0., 0.];
    });
    assert!(
        FPBDJointConstraints::new()
            .add_constraint(0, 1, bad_settings)
            .is_err()
    );
    let clamped = joint_settings(|settings| {
        settings.linear_projection = 5.;
    });
    let mut container = FPBDJointConstraints::new();
    container
        .add_constraint(0, 1, clamped)
        .map_err(|error| format!("Add clamped joint: {error}"))?;
    assert!(close(
        container
            .get_constraint(0)
            .ok_or("Missing clamped joint")?
            .settings
            .linear_projection,
        1.,
        1e-12
    ));
    Ok(())
}

/// Run all Chaos joint constraint unit checks.
pub fn run() -> Result<(), String> {
    locked_linear_contacts().map_err(|error| format!("Locked linear joints: {error}"))?;
    linear_limits_and_drives().map_err(|error| format!("Linear limits and drives: {error}"))?;
    angular_limits_and_drives().map_err(|error| format!("Angular limits and drives: {error}"))?;
    breakable_joints().map_err(|error| format!("Breakable joints: {error}"))?;
    convergence_and_validation()
        .map_err(|error| format!("Joint convergence and validation: {error}"))?;
    Ok(())
}
