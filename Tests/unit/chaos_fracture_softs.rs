use chaos::pbd_stiffness::FPBDStiffness;
use chaos::softs_evolution::FEvolution;
use chaos::softs_evolution_linear_system::{
    FEvolutionLinearSystem, FEvolutionLinearSystemSolverParameters,
};

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Verify PBD stiffness clamping, fits and lookup table updates.
fn pbd_stiffness() -> Result<(), String> {
    let mut stiffness = FPBDStiffness::new([0., 1.], 1000., 1.)
        .map_err(|error| format!("Build PBD stiffness: {error}"))?;
    assert_eq!(stiffness.get_weighted_value(), [0., 1.]);
    assert!(close(
        FPBDStiffness::calc_exponential_parameter_fit(1000., 1000_f64.ln(), 0.),
        0.,
        1e-12
    ));
    assert!(close(
        FPBDStiffness::calc_exponential_parameter_fit(1000., 1000_f64.ln(), 1.),
        1.,
        1e-12
    ));
    let middle = FPBDStiffness::calc_exponential_parameter_fit(1000., 1000_f64.ln(), 0.5);
    assert!(middle > 0. && middle < 1.);
    stiffness
        .apply_pbd_values(1. / 60., 2)
        .map_err(|error| format!("Apply PBD stiffness: {error}"))?;
    assert!(close(stiffness.values[0], 0., 1e-12));
    assert!(close(stiffness.values[15], 1., 1e-12));
    assert!(stiffness.values[8] > 0. && stiffness.values[8] < 1.);
    stiffness
        .apply_xpbd_values(1.)
        .map_err(|error| format!("Apply XPBD stiffness: {error}"))?;
    assert!(close(stiffness.values[15], 1., 1e-12));
    stiffness
        .set_weighted_value([2., -1.], 1.)
        .map_err(|error| format!("Clamp stiffness: {error}"))?;
    assert_eq!(stiffness.get_weighted_value(), [1., 0.]);
    assert!(stiffness.set_weighted_value([f64::NAN, 0.], 1.).is_err());
    assert!(stiffness.apply_pbd_values(0.1, 0).is_err());
    assert!(stiffness.apply_pbd_values(0., 1).is_err());
    assert!(stiffness.apply_xpbd_values(-1.).is_err());
    assert!(FPBDStiffness::new([0., 1.], 1., 1.).is_err());
    let defaults = FPBDStiffness::default();
    assert_eq!(defaults.get_weighted_value(), [0., 0.]);
    Ok(())
}

/// Verify soft-body particle integration and spring projection.
fn softs_evolution() -> Result<(), String> {
    let mut evolution = FEvolution::new();
    assert_eq!(evolution.get_step(), 0);
    let first = evolution
        .add_particle([0., 0., 0.], 0.)
        .map_err(|error| format!("Add soft particle: {error}"))?;
    let second = evolution
        .add_particle([2., 0., 0.], 1.)
        .map_err(|error| format!("Add soft particle: {error}"))?;
    assert_eq!(first, 0);
    assert_eq!(second, 1);
    evolution
        .add_spring(0, 1, 1., 1.)
        .map_err(|error| format!("Add soft spring: {error}"))?;
    evolution
        .set_gravity([0., 0., 0.])
        .map_err(|error| format!("Set soft gravity: {error}"))?;
    evolution
        .set_num_iterations(2)
        .map_err(|error| format!("Set soft iterations: {error}"))?;
    evolution
        .step(0.01)
        .map_err(|error| format!("Step soft body: {error}"))?;
    let positions = evolution.get_positions();
    assert_eq!(positions[0], [0., 0., 0.]);
    assert!(close(positions[1][0], 1., 1e-9));
    assert!(evolution.get_velocities()[1][0] < 0.);
    assert!(close(evolution.get_time(), 0.01, 1e-12));
    assert_eq!(evolution.get_step(), 1);
    assert!(close(evolution.get_inverse_masses()[1], 1., 1e-12));

    let mut falling = FEvolution::new();
    falling
        .add_particle([0., 0., 10.], 1.)
        .map_err(|error| format!("Add falling particle: {error}"))?;
    falling
        .set_gravity([0., 0., -10.])
        .map_err(|error| format!("Set falling gravity: {error}"))?;
    falling
        .step(0.1)
        .map_err(|error| format!("Step falling particle: {error}"))?;
    assert!(falling.get_positions()[0][2] < 10.);
    assert!(falling.get_velocities()[0][2] < 0.);

    assert!(evolution.add_particle([f64::NAN, 0., 0.], 1.).is_err());
    assert!(evolution.add_spring(0, 0, 1., 1.).is_err());
    assert!(evolution.add_spring(0, 9, 1., 1.).is_err());
    assert!(evolution.set_num_iterations(0).is_err());
    assert!(evolution.step(0.).is_err());
    assert!(evolution.set_gravity([0., 0., f64::NAN]).is_err());
    Ok(())
}

/// Verify conjugate gradient solve and parameter handling.
fn linear_system() -> Result<(), String> {
    let parameters = FEvolutionLinearSystemSolverParameters::default();
    assert_eq!(parameters.max_num_cg_iterations, 50);
    assert!(!parameters.do_quasistatics);
    assert!(!parameters.xpbd_initial_guess);
    let mut system = FEvolutionLinearSystem::new();
    assert!(system.solve().is_err());
    system.set_parameters(FEvolutionLinearSystemSolverParameters {
        max_num_cg_iterations: 100,
        cg_residual_tolerance: 1e-10,
        ..Default::default()
    });
    system
        .set_system(vec![vec![4., 1.], vec![1., 3.]], vec![1., 2.])
        .map_err(|error| format!("Set linear system: {error}"))?;
    let solution = system
        .solve()
        .map_err(|error| format!("Solve linear system: {error}"))?;
    assert!(close(solution[0], 1. / 11., 1e-6));
    assert!(close(solution[1], 7. / 11., 1e-6));
    assert_eq!(system.get_solution(), solution.as_slice());
    assert!(system.get_last_residual() <= 1e-3);
    assert!(system.set_system(vec![vec![1., 1.]], vec![1., 2.]).is_err());
    assert!(system.set_system(vec![], vec![]).is_err());
    assert!(
        system
            .set_system(vec![vec![f64::NAN, 0.], vec![0., 1.]], vec![1., 2.])
            .is_err()
    );
    Ok(())
}

/// Run all PBD stiffness, soft-body evolution and linear system checks.
pub fn run() -> Result<(), String> {
    pbd_stiffness().map_err(|error| format!("PBD stiffness: {error}"))?;
    softs_evolution().map_err(|error| format!("Softs evolution: {error}"))?;
    linear_system().map_err(|error| format!("Softs linear system: {error}"))?;
    Ok(())
}
