use chaos::per_cell_gravity::TPerCellGravity;
use chaos::per_particle_damp_velocity::FPerParticleDampVelocity;
use chaos::per_particle_euler_step_velocity::FPerParticleEulerStepVelocity;
use chaos::per_particle_external_forces::FPerParticleExternalForces;
use chaos::per_particle_gravity::FPerParticleGravity;
use chaos::per_particle_init_force::FPerParticleInitForce;
use chaos::per_particle_pbd_ground_constraint::FPerParticlePBDGroundConstraint;
use chaos::per_particle_pbdeuler_step::FPerParticlePBDEulerStep;
use chaos::softs_simulation_space::{EChaosSoftsLocalDampingSpace, EChaosSoftsSimulationSpace};

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Verify per-particle gravity groups and acceleration application.
fn gravity_rule() -> Result<(), String> {
    let defaults = FPerParticleGravity::default();
    assert!(close(defaults.get_acceleration(0)?[2], -980.665, 1e-12));
    let mut gravity = FPerParticleGravity::new([0., 0., -10.]);
    assert_eq!(gravity.get_acceleration(3)?, [0., 0., -10.]);
    gravity.set_acceleration([4., 5., 6.], 2)?;
    assert_eq!(gravity.get_acceleration(2)?, [4., 5., 6.]);
    assert!(gravity.set_acceleration([0.; 3], 8).is_err());
    assert!(gravity.get_acceleration(8).is_err());
    let mut acceleration = [1., 1., 1.];
    gravity.apply(true, 2, &mut acceleration)?;
    assert_eq!(acceleration, [5., 6., 7.]);
    gravity.apply(false, 2, &mut acceleration)?;
    assert_eq!(acceleration, [5., 6., 7.]);
    assert!(gravity.apply(true, 8, &mut acceleration).is_err());
    Ok(())
}

/// Verify Euler velocity integration and force initialization.
fn velocity_and_force_rules() -> Result<(), String> {
    let euler = FPerParticleEulerStepVelocity::new();
    let mut velocity = [1., 2., 3.];
    let mut angular = [0.; 3];
    euler.apply(
        &mut velocity,
        &mut angular,
        [10., 0., 0.],
        [0., 1., 0.],
        1.,
        0.5,
    )?;
    assert_eq!(velocity, [6., 2., 3.]);
    assert_eq!(angular, [0., 0.5, 0.]);
    let unchanged = velocity;
    euler.apply(
        &mut velocity,
        &mut angular,
        [10., 0., 0.],
        [0., 1., 0.],
        0.,
        0.5,
    )?;
    assert_eq!(velocity, unchanged);
    assert!(
        euler
            .apply(&mut velocity, &mut angular, [0.; 3], [0.; 3], 1., 0.,)
            .is_err()
    );
    let init_force = FPerParticleInitForce::new();
    init_force.apply(&mut velocity, &mut angular);
    assert_eq!(velocity, [0.; 3]);
    assert_eq!(angular, [0.; 3]);
    Ok(())
}

/// Verify PBD Euler position integration.
fn pbd_euler_step() -> Result<(), String> {
    let step = FPerParticlePBDEulerStep::new();
    let predicted = step.apply_helper([1., 2., 3.], [2., 0., -1.], 0.5)?;
    assert_eq!(predicted, [2., 2., 2.5]);
    assert!(step.apply_helper([0.; 3], [1.; 3], 0.).is_err());
    assert!(step.apply_helper([0.; 3], [1.; 3], -1.).is_err());
    Ok(())
}

/// Verify local velocity damping toward a reference state.
fn damp_velocity_rule() -> Result<(), String> {
    let mut damping = FPerParticleDampVelocity::new(0.01);
    assert!(damping.is_enabled());
    assert!(close(damping.linear_coefficient, 0.01, 1e-12));
    damping.update_position_based_state([0.; 3], [0.; 3], [0., 0., 1.])?;
    let mut velocity = [10., 0., 0.];
    damping.apply([1., 0., 0.], &mut velocity)?;
    assert!(close(velocity[0], 9.9, 1e-12));
    assert!(close(velocity[1], -0.01, 1e-12));
    assert!(close(velocity[2], 0., 1e-12));
    damping.update_position_based_state([0.; 3], [2., 0., 0.], [0.; 3])?;
    let mut velocity = [10., 0., 0.];
    damping.apply([0., 0., 0.], &mut velocity)?;
    assert!(close(velocity[0], 9.92, 1e-12));
    let mut disabled = FPerParticleDampVelocity::new(0.);
    assert!(!disabled.is_enabled());
    assert!(
        disabled
            .update_position_based_state([f64::NAN, 0., 0.], [0.; 3], [0.; 3])
            .is_err()
    );
    assert!(disabled.apply([0.; 3], &mut velocity).is_ok());
    let defaults = FPerParticleDampVelocity::default();
    assert!(close(defaults.linear_coefficient, 0.01, 1e-12));
    Ok(())
}

/// Verify cell gravity, external forces, ground constraint and space enums.
fn cell_forces_and_spaces() -> Result<(), String> {
    let defaults = TPerCellGravity::default();
    assert_eq!(defaults.acceleration, [0., -9.8, 0.]);
    let gravity = TPerCellGravity::new([0., 1., 0.], 2.)
        .map_err(|error| format!("Build cell gravity: {error}"))?;
    assert_eq!(gravity.acceleration, [0., 2., 0.]);
    let mut component = 1.;
    gravity
        .apply(1, &mut component, 0.5)
        .map_err(|error| format!("Apply cell gravity: {error}"))?;
    assert!(close(component, 2., 1e-12));
    assert!(gravity.apply(3, &mut component, 0.5).is_err());
    assert!(TPerCellGravity::new([f64::NAN, 0., 0.], 1.).is_err());

    let external = FPerParticleExternalForces::new();
    let mut force = [1., 2., 3.];
    let mut torque = [0.; 3];
    external.apply(&mut force, [1., 0., 0.], &mut torque, [0., 1., 0.]);
    assert_eq!(force, [2., 2., 3.]);
    assert_eq!(torque, [0., 1., 0.]);

    let ground = FPerParticlePBDGroundConstraint::new(0.5)
        .map_err(|error| format!("Build ground constraint: {error}"))?;
    let mut position = [-1., 0.2, 3.];
    ground
        .apply(&mut position, 1.)
        .map_err(|error| format!("Apply ground constraint: {error}"))?;
    assert_eq!(position, [-1., 0.5, 3.]);
    ground
        .apply(&mut position, 1.)
        .map_err(|error| format!("Apply ground constraint again: {error}"))?;
    assert_eq!(position[1], 0.5);
    let mut fixed_position = [0., 0., 0.];
    ground
        .apply(&mut fixed_position, 0.)
        .map_err(|error| format!("Apply fixed ground constraint: {error}"))?;
    assert_eq!(fixed_position[1], 0.);
    assert!(ground.apply(&mut position, -1.).is_err());
    assert!(FPerParticlePBDGroundConstraint::new(f64::NAN).is_err());

    assert_eq!(EChaosSoftsSimulationSpace::WorldSpace as u8, 0);
    assert_eq!(EChaosSoftsSimulationSpace::ComponentSpace as u8, 1);
    assert_eq!(EChaosSoftsSimulationSpace::ReferenceBoneSpace as u8, 2);
    assert_eq!(EChaosSoftsLocalDampingSpace::CenterOfMass as u8, 0);
    assert_eq!(EChaosSoftsLocalDampingSpace::ReferenceBoneSpace as u8, 1);
    Ok(())
}

/// Run all per-particle rule checks.
pub fn run() -> Result<(), String> {
    gravity_rule().map_err(|error| format!("Per-particle gravity: {error}"))?;
    velocity_and_force_rules().map_err(|error| format!("Per-particle velocity rules: {error}"))?;
    pbd_euler_step().map_err(|error| format!("Per-particle PBD Euler step: {error}"))?;
    damp_velocity_rule().map_err(|error| format!("Per-particle damping: {error}"))?;
    cell_forces_and_spaces().map_err(|error| format!("Cell forces and spaces: {error}"))?;
    Ok(())
}
