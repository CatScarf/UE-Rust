use chaos::FCollisionShape;
use chaos::chaos_marshalling_manager::{FChaosMarshallingManager, FPushPhysicsData};
use chaos::particle_handle::FPBDRigidParticles;
use chaos::pbd_position_constraints::FPBDPositionConstraints;
use chaos::xpbd_corotated_constraints::FXPBDCorotatedTetrahedralConstraints;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Build the identity quaternion.
fn identity() -> ue_core::transform::FQuat {
    ue_core::transform::FQuat([0., 0., 0., 1.])
}

/// Compute the signed tetrahedron volume of four points.
fn tetra_volume(points: [[f64; 3]; 4]) -> f64 {
    let a = [
        points[1][0] - points[0][0],
        points[1][1] - points[0][1],
        points[1][2] - points[0][2],
    ];
    let b = [
        points[2][0] - points[0][0],
        points[2][1] - points[0][1],
        points[2][2] - points[0][2],
    ];
    let c = [
        points[3][0] - points[0][0],
        points[3][1] - points[0][1],
        points[3][2] - points[0][2],
    ];
    let cross = [
        b[1] * c[2] - b[2] * c[1],
        b[2] * c[0] - b[0] * c[2],
        b[0] * c[1] - b[1] * c[0],
    ];
    (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.
}

/// Verify position constraint swap removal and target projection.
fn position_constraints() -> Result<(), String> {
    let shape = FCollisionShape::sphere(0.5).map_err(|error| format!("Build sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    particles
        .add_dynamic(shape, 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add particle: {error}"))?;
    let mut constraints = FPBDPositionConstraints::new();
    let index = constraints
        .add_constraint(0, [1., 2., 3.])
        .map_err(|error| format!("Add position constraint: {error}"))?;
    assert_eq!(index, 0);
    assert_eq!(constraints.num_constraints(), 1);
    assert_eq!(constraints.get_particle(0)?, 0);
    constraints
        .replace(0, [4., 5., 6.])
        .map_err(|error| format!("Replace target: {error}"))?;
    constraints
        .apply_position_constraints(&mut particles, 0.1, 2)
        .map_err(|error| format!("Apply position constraints: {error}"))?;
    assert_eq!(
        particles
            .get(0)
            .ok_or("Missing position particle")?
            .position,
        [4., 5., 6.]
    );
    assert_eq!(
        constraints
            .add_constraint(0, [0., 0., 0.])
            .map_err(|error| format!("Add second constraint: {error}"))?,
        1
    );
    assert_eq!(constraints.num_constraints(), 2);
    constraints
        .remove_constraint(0)
        .map_err(|error| format!("Remove constraint: {error}"))?;
    assert_eq!(constraints.num_constraints(), 1);
    assert_eq!(constraints.get_constraint_position(0)?, [0., 0., 0.]);
    constraints
        .set_constraint_enabled(0, false)
        .map_err(|error| format!("Disable constraint: {error}"))?;
    constraints
        .apply_position_constraints(&mut particles, 0.1, 1)
        .map_err(|error| format!("Apply disabled constraint: {error}"))?;
    assert_eq!(
        particles
            .get(0)
            .ok_or("Missing position particle")?
            .position,
        [4., 5., 6.]
    );
    assert!(constraints.add_constraint(0, [f64::NAN, 0., 0.]).is_err());
    assert!(constraints.replace(9, [0.; 3]).is_err());
    assert!(constraints.remove_constraint(9).is_err());
    let missing = FPBDPositionConstraints::new();
    assert_eq!(missing.num_constraints(), 0);
    let mut invalid = FPBDPositionConstraints::new();
    invalid
        .add_constraint(9, [0.; 3])
        .map_err(|error| format!("Add missing constraint: {error}"))?;
    assert!(
        invalid
            .apply_position_constraints(&mut particles, 0.1, 1)
            .is_err()
    );
    Ok(())
}

/// Verify corotated tetrahedral constraints restore the rest tetrahedron.
fn corotated_constraints() -> Result<(), String> {
    let rest = [[0., 0., 0.], [0., 0., 1.], [0., 1., 0.], [1., 0., 0.]];
    let mut constraints =
        FXPBDCorotatedTetrahedralConstraints::new(0, 4, vec![[0, 3, 2, 1]], vec![rest], 10., 0.3)
            .map_err(|error| format!("Build corotated constraints: {error}"))?;
    assert!(close(constraints.get_e_mesh(), 10., 1e-12));
    assert!(close(constraints.get_nu_mesh(), 0.3, 1e-12));
    assert_eq!(constraints.get_constraints(), &[[0, 3, 2, 1]]);
    assert!(close(constraints.get_stiffness(), 1., 1e-12));
    let mut positions = vec![[0., 0., 0.], [0.5, 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let initial = tetra_volume([positions[0], positions[1], positions[2], positions[3]]);
    constraints
        .apply(&mut positions, &[1.; 4], 0.1, 1)
        .map_err(|error| format!("Apply corotated constraints: {error}"))?;
    let final_volume = tetra_volume([positions[0], positions[1], positions[2], positions[3]]);
    assert!(final_volume > initial);
    assert!(close(final_volume.abs(), 1. / 6., 1e-6));
    constraints
        .set_properties(0.5)
        .map_err(|error| format!("Set corotated stiffness: {error}"))?;
    assert!(close(constraints.get_stiffness(), 0.5, 1e-12));
    constraints
        .reset_rest_positions(&positions)
        .map_err(|error| format!("Reset corotated rest: {error}"))?;
    assert!(
        FXPBDCorotatedTetrahedralConstraints::new(0, 4, vec![[0, 3, 2, 1]], vec![rest], 0., 0.3)
            .is_err()
    );
    assert!(
        FXPBDCorotatedTetrahedralConstraints::new(0, 4, vec![[0, 3, 2, 1]], vec![rest], 10., 0.5)
            .is_err()
    );
    assert!(constraints.apply(&mut positions, &[1.; 4], 0., 1).is_err());
    Ok(())
}

/// Verify marshalling manager queue draining, history and consumer data.
fn marshalling_manager() -> Result<(), String> {
    let mut manager = FChaosMarshallingManager::new();
    manager
        .add_dirty_proxy(7)
        .map_err(|error| format!("Add dirty proxy: {error}"))?;
    assert!(manager.add_dirty_proxy(7).is_err());
    assert_eq!(manager.num_dirty_proxies(), 1);
    manager.add_sim_command(3);
    manager.add_sim_command(4);
    assert_eq!(manager.num_sim_commands(), 2);
    let data = manager.build_push_data(1.5);
    assert_eq!(data.dirty_proxies, vec![7]);
    assert_eq!(data.sim_commands, vec![3, 4]);
    assert!(close(data.time, 1.5, 1e-12));
    assert_eq!(manager.num_dirty_proxies(), 0);
    assert_eq!(manager.num_sim_commands(), 0);
    assert_eq!(manager.get_history().len(), 1);
    assert!(manager.get_history().last().is_some());
    manager.set_consumer_data(data.clone());
    assert_eq!(manager.get_consumer_data(), Some(&data));
    assert!(!data.is_empty());
    assert!(FPushPhysicsData::default().is_empty());
    manager.add_sim_command(9);
    manager.clear_sim_commands();
    assert_eq!(manager.num_sim_commands(), 0);
    manager
        .add_dirty_proxy(8)
        .map_err(|error| format!("Add dirty proxy: {error}"))?;
    assert!(manager.remove_dirty_proxy(8));
    assert!(!manager.remove_dirty_proxy(8));
    manager.reset();
    assert_eq!(manager.num_dirty_proxies(), 0);
    assert!(manager.get_consumer_data().is_none());
    assert!(manager.get_history().is_empty());
    Ok(())
}

/// Run all deformable, position and marshalling unit checks.
pub fn run() -> Result<(), String> {
    position_constraints().map_err(|error| format!("Position constraints: {error}"))?;
    corotated_constraints().map_err(|error| format!("Corotated constraints: {error}"))?;
    marshalling_manager().map_err(|error| format!("Marshalling manager: {error}"))?;
    Ok(())
}
