use chaos::cluster_union_stress_solver::{FClusterUnionStressSolver, FConnectionEvalResult};
use chaos::defines::FChaosPhysicsMaterialStrength;
use chaos::pbd_bending_constraints::{FPBDBendingConstraints, calc_angle};
use chaos::pbd_evolution::FPBDEvolution;
use chaos::pbd_long_range_constraints::{FPBDLongRangeConstraints, FTether};

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Verify long-range tether constraints shrink stretched cloth segments.
fn tether_constraints() -> Result<(), String> {
    let tether = FTether {
        start_index: 0,
        end_index: 1,
        ref_length: 1.,
    };
    let constraints = FPBDLongRangeConstraints::new(vec![tether], 0, 2, 1., 1.)
        .map_err(|error| format!("Build tether constraints: {error}"))?;
    assert_eq!(constraints.tethers().len(), 1);
    assert_eq!(constraints.particle_offset(), 0);
    assert_eq!(constraints.particle_count(), 2);
    let mut positions = vec![[0., 0., 0.], [5., 0., 0.]];
    let inverse_masses = [0., 1.];
    constraints
        .apply_constraints(&mut positions, &inverse_masses, 1. / 60., 1)
        .map_err(|error| format!("Apply tether: {error}"))?;
    assert!(close(positions[1][0], 1., 1e-9));
    assert_eq!(positions[0], [0., 0., 0.]);

    let mut slack = vec![[0., 0., 0.], [0.5, 0., 0.]];
    constraints
        .apply_constraints(&mut slack, &inverse_masses, 1. / 60., 3)
        .map_err(|error| format!("Apply slack tether: {error}"))?;
    assert!(close(slack[1][0], 0.5, 1e-12));

    let mut scaled = FPBDLongRangeConstraints::new(
        vec![FTether {
            start_index: 0,
            end_index: 1,
            ref_length: 1.,
        }],
        0,
        2,
        0.5,
        100.,
    )
    .map_err(|error| format!("Build scaled tethers: {error}"))?;
    assert!(close(scaled.tether_scale(), 10., 1e-12));
    scaled
        .set_properties(0.5, 2.)
        .map_err(|error| format!("Set tether properties: {error}"))?;
    assert!(close(scaled.stiffness(), 0.5, 1e-12));
    assert!(close(scaled.tether_scale(), 2., 1e-12));
    assert!(scaled.set_properties(f64::NAN, 1.).is_err());
    let mut positions = vec![[0., 0., 0.], [5., 0., 0.]];
    scaled
        .apply_constraints(&mut positions, &inverse_masses, 1. / 60., 1)
        .map_err(|error| format!("Apply scaled tether: {error}"))?;
    assert!(positions[1][0] > 2.);

    let invalid = FPBDLongRangeConstraints::new(
        vec![FTether {
            start_index: 0,
            end_index: 2,
            ref_length: 1.,
        }],
        0,
        2,
        1.,
        1.,
    );
    assert!(invalid.is_err());
    let constraints = FPBDLongRangeConstraints::new(
        vec![FTether {
            start_index: 0,
            end_index: 1,
            ref_length: 1.,
        }],
        0,
        2,
        1.,
        1.,
    )
    .map_err(|error| format!("Build small tether constraints: {error}"))?;
    assert!(
        constraints
            .apply_constraints(&mut positions[..1], &inverse_masses, 1. / 60., 1)
            .is_err()
    );
    Ok(())
}

/// Verify dihedral bending gradients, rest angles and buckling selection.
fn bending_constraints() -> Result<(), String> {
    let base = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let initial_angle = calc_angle(base[0], base[1], base[2], base[3]);
    assert!(close(initial_angle, std::f64::consts::FRAC_PI_2, 1e-9));
    let mut bending = FPBDBendingConstraints::new(vec![[0, 1, 2, 3]], vec![0.], 0, 4, 0.5, 0., 1.)
        .map_err(|error| format!("Build bending constraints: {error}"))?;
    let mut positions = base.to_vec();
    let inverse_masses = [1.; 4];
    bending
        .apply_constraints(&mut positions, &inverse_masses, 1. / 60., 8)
        .map_err(|error| format!("Apply bending: {error}"))?;
    let final_angle = calc_angle(positions[0], positions[1], positions[2], positions[3]);
    assert!(final_angle.is_finite());
    assert!(final_angle < initial_angle);
    assert!(!bending.get_is_buckled()[0]);
    assert_eq!(bending.get_constraints(), &[[0, 1, 2, 3]]);

    let mut flat = base.to_vec();
    let mut reset = FPBDBendingConstraints::new(vec![[0, 1, 2, 3]], vec![0.], 0, 4, 1., 0., 1.)
        .map_err(|error| format!("Build rest angle constraints: {error}"))?;
    reset
        .reset_rest_angles(&flat)
        .map_err(|error| format!("Reset rest angle: {error}"))?;
    assert!(close(reset.get_rest_angles()[0], initial_angle, 1e-9));
    reset
        .apply_constraints(&mut flat, &inverse_masses, 1. / 60., 1)
        .map_err(|error| format!("Apply unchanged bending: {error}"))?;
    assert_eq!(flat, base);

    let mut buckled = FPBDBendingConstraints::new(vec![[0, 1, 2, 3]], vec![0.], 0, 4, 1., 1., 0.)
        .map_err(|error| format!("Build buckled constraints: {error}"))?;
    let mut positions = base.to_vec();
    buckled
        .apply_constraints(&mut positions, &inverse_masses, 1. / 60., 1)
        .map_err(|error| format!("Apply buckled bending: {error}"))?;
    assert!(buckled.get_is_buckled()[0]);
    assert_eq!(positions, base);

    assert!(FPBDBendingConstraints::new(vec![[0, 1, 2, 3]], vec![], 0, 4, 1., 0., 1.).is_err());
    assert!(FPBDBendingConstraints::new(vec![[0, 1, 2, 4]], vec![0.], 0, 4, 1., 0., 1.).is_err());
    let mut bending = FPBDBendingConstraints::new(vec![[0, 1, 2, 3]], vec![0.], 0, 4, 1., 0., 1.)
        .map_err(|error| format!("Build bending validation: {error}"))?;
    let mut positions = base.to_vec();
    assert!(
        bending
            .apply_constraints(&mut positions, &inverse_masses, 1. / 60., 0)
            .is_err()
    );
    Ok(())
}

/// Verify cloth evolution with edge, tether and gravity integration.
fn cloth_evolution() -> Result<(), String> {
    let mut evolution = FPBDEvolution::new([0., 0., 0.], 4)
        .map_err(|error| format!("Build cloth evolution: {error}"))?;
    evolution
        .add_particle([0., 0., 0.], 0.)
        .map_err(|error| format!("Add cloth particle: {error}"))?;
    evolution
        .add_particle([2., 0., 0.], 1.)
        .map_err(|error| format!("Add cloth particle: {error}"))?;
    evolution
        .add_edge_constraint(0, 1, 1., 1.)
        .map_err(|error| format!("Add cloth edge: {error}"))?;
    evolution
        .step(1. / 60.)
        .map_err(|error| format!("Step cloth evolution: {error}"))?;
    let positions = evolution.positions();
    assert!(close(positions[1][0] - positions[0][0], 1., 1e-9));
    assert_eq!(positions[0], [0., 0., 0.]);

    let mut free = FPBDEvolution::new([0., 0., 0.], 4)
        .map_err(|error| format!("Build free cloth evolution: {error}"))?;
    free.add_particle([0., 0., 0.], 1.)
        .map_err(|error| format!("Add free particle: {error}"))?;
    free.add_particle([2., 0., 0.], 1.)
        .map_err(|error| format!("Add free particle: {error}"))?;
    free.add_edge_constraint(0, 1, 1., 1.)
        .map_err(|error| format!("Add free edge: {error}"))?;
    free.step(1. / 60.)
        .map_err(|error| format!("Step free cloth: {error}"))?;
    assert!(close(
        free.positions()[1][0] - free.positions()[0][0],
        1.,
        1e-9
    ));

    let mut tethered = FPBDEvolution::new([0., 0., 0.], 2)
        .map_err(|error| format!("Build tethered evolution: {error}"))?;
    tethered
        .add_particle([0., 0., 0.], 0.)
        .map_err(|error| format!("Add tethered particle: {error}"))?;
    tethered
        .add_particle([1., 0., 0.], 1.)
        .map_err(|error| format!("Add tethered particle: {error}"))?;
    let long_range = FPBDLongRangeConstraints::new(
        vec![FTether {
            start_index: 0,
            end_index: 1,
            ref_length: 0.2,
        }],
        0,
        2,
        1.,
        1.,
    )
    .map_err(|error| format!("Build evolution tethers: {error}"))?;
    tethered.set_long_range(long_range);
    tethered
        .step(1. / 60.)
        .map_err(|error| format!("Step tethered evolution: {error}"))?;
    assert!(close(tethered.positions()[1][0], 0.2, 1e-9));

    let mut falling = FPBDEvolution::new([0., 0., -10.], 2)
        .map_err(|error| format!("Build falling evolution: {error}"))?;
    falling
        .add_particle([0., 0., 10.], 1.)
        .map_err(|error| format!("Add falling particle: {error}"))?;
    falling
        .step(0.1)
        .map_err(|error| format!("Step falling cloth: {error}"))?;
    assert!(falling.positions()[0][2] < 10.);
    assert!(falling.velocities()[0][2] < 0.);
    assert!(FPBDEvolution::new([0.; 3], 0).is_err());
    assert!(falling.step(0.).is_err());
    Ok(())
}

/// Verify cluster union stress evaluation, propagation and material thresholds.
fn cluster_stress() -> Result<(), String> {
    let result = FConnectionEvalResult {
        compression_stress_ratio: 0.5,
        tensile_stress_ratio: 1.2,
        shear_stress_ratio: 0.3,
    };
    assert!(close(result.get_max_stress_ratio() as f64, 1.2, 1e-6));
    assert!(result.has_failed());
    assert!(result.is_greater_than(1.));
    assert!(!FConnectionEvalResult::default().has_failed());

    let mut solver = FClusterUnionStressSolver::new();
    assert!(solver.solve().is_err());
    let root = solver
        .add_node(100., [0., 0., 0.], true)
        .map_err(|error| format!("Add stress node: {error}"))?;
    let middle = solver
        .add_node(1_000_000., [0., 0., 100.], false)
        .map_err(|error| format!("Add stress node: {error}"))?;
    let top = solver
        .add_node(1_000_000., [0., 0., 200.], false)
        .map_err(|error| format!("Add stress node: {error}"))?;
    solver
        .add_connection(root, middle, 1., [0., 0., 50.], [0., 0., 1.])
        .map_err(|error| format!("Add stress connection: {error}"))?;
    solver
        .add_connection(middle, top, 1., [0., 0., 150.], [0., 0., 1.])
        .map_err(|error| format!("Add stress connection: {error}"))?;
    let results = solver
        .solve()
        .map_err(|error| format!("Solve cluster stress: {error}"))?;
    assert!(!results.is_empty());
    assert!(results[0].connection_result.has_failed());
    assert!(results[0].connection_result.get_max_stress_ratio() > 1.);

    solver
        .set_material_strength(FChaosPhysicsMaterialStrength::default(), 1.0e12)
        .map_err(|error| format!("Set high strength: {error}"))?;
    let results = solver
        .solve()
        .map_err(|error| format!("Solve high strength stress: {error}"))?;
    assert!(results.is_empty());

    assert!(solver.set_total_mass(0.).is_err());
    assert!(
        solver
            .set_material_strength(FChaosPhysicsMaterialStrength::default(), 0.)
            .is_err()
    );
    assert!(solver.add_node(0., [0.; 3], false).is_err());
    assert!(
        solver
            .add_connection(0, 9, 1., [0.; 3], [0., 0., 1.])
            .is_err()
    );
    Ok(())
}

/// Run all Chaos cloth and cluster destruction unit checks.
pub fn run() -> Result<(), String> {
    tether_constraints().map_err(|error| format!("Tether constraints: {error}"))?;
    bending_constraints().map_err(|error| format!("Bending constraints: {error}"))?;
    cloth_evolution().map_err(|error| format!("Cloth evolution: {error}"))?;
    cluster_stress().map_err(|error| format!("Cluster stress: {error}"))?;
    Ok(())
}
