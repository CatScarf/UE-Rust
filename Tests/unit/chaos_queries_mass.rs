use chaos::FCollisionShape;
use chaos::geometry_queries::{make_pose, overlap_query, sweep_query};
use chaos::kinematic_targets::{EKinematicTargetMode, FKinematicTarget};
use chaos::mass_properties;
use chaos::physics_solver_base::FPhysicsSolverBase;
use chaos::spatial_acceleration_collection::TSpatialAccelerationCollection;
use ue_core::transform::FQuat;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Build axis-aligned bounds from a center and half extent.
fn bounds(center: [f64; 3], half: f64) -> chaos::FAABB3 {
    chaos::FAABB3::new(
        [center[0] - half, center[1] - half, center[2] - half],
        [center[0] + half, center[1] + half, center[2] + half],
    )
}

/// Verify spatial collection insertion, raycast, sweep and updates.
fn spatial_collection() -> Result<(), String> {
    let mut collection = TSpatialAccelerationCollection::new();
    collection
        .add_element(1, bounds([0., 0., 0.], 1.))
        .map_err(|error| format!("Add collection element: {error}"))?;
    collection
        .add_element(2, bounds([5., 0., 0.], 1.))
        .map_err(|error| format!("Add collection element: {error}"))?;
    assert_eq!(collection.num_elements(), 2);
    assert!(collection.add_element(1, bounds([0.; 3], 1.)).is_err());
    assert_eq!(collection.get_bounds(1), Some(bounds([0.; 3], 1.)));
    assert_eq!(collection.get_bounds(9), None);
    let mut hits = Vec::new();
    collection.raycast([-5., 0., 0.], [1., 0., 0.], 15., |payload, hit| {
        hits.push((payload, hit.entry));
    });
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].0, 1);
    assert!(close(hits[0].1, 4., 1e-9));
    let mut short_hits = 0usize;
    collection.raycast([-5., 0., 0.], [1., 0., 0.], 3., |_, _| {
        short_hits += 1;
    });
    assert_eq!(short_hits, 0);
    let mut swept = Vec::new();
    collection.sweep(
        [-5., 0., 0.],
        [1., 0., 0.],
        15.,
        [0.5, 0.5, 0.5],
        |payload| swept.push(payload),
    );
    assert_eq!(swept, vec![1, 2]);
    assert!(
        collection
            .update_element(2, bounds([10., 0., 0.], 1.))
            .map_err(|error| format!("Update collection element: {error}"))?
    );
    assert!(
        !collection
            .update_element(9, bounds([0.; 3], 1.))
            .map_err(|error| format!("Update missing element: {error}"))?
    );
    let mut visited = Vec::new();
    collection.visit_all_spatial_indices(|payload| visited.push(payload));
    assert_eq!(visited, vec![1, 2]);
    assert!(collection.remove_element(1));
    assert!(!collection.remove_element(1));
    assert_eq!(collection.num_elements(), 1);
    Ok(())
}

/// Verify overlap and sweep geometry queries.
fn geometry_queries() -> Result<(), String> {
    let box_shape = FCollisionShape::box_shape([1., 1., 1.])
        .map_err(|error| format!("Build query box: {error}"))?;
    let first = make_pose([0., 0., 0.]);
    let overlapping = make_pose([1.5, 0., 0.]);
    let mtd = overlap_query(&box_shape, &first, &box_shape, &overlapping, 0.)
        .map_err(|error| format!("Overlap query: {error}"))?
        .ok_or("Overlapping boxes produced no overlap")?;
    assert!(mtd.penetration > 0.);
    assert!(mtd.normal.iter().all(|value| value.is_finite()));
    assert!(mtd.position.iter().all(|value| value.is_finite()));
    let separated = make_pose([3., 0., 0.]);
    assert!(
        overlap_query(&box_shape, &first, &box_shape, &separated, 0.)
            .map_err(|error| format!("Separated overlap query: {error}"))?
            .is_none()
    );
    let sphere =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build query sphere: {error}"))?;
    let sphere_start = make_pose([-3., 0., 0.]);
    let hit = sweep_query(
        &sphere,
        &sphere_start,
        &box_shape,
        &first,
        [1., 0., 0.],
        10.,
        0.,
    )
    .map_err(|error| format!("Sweep query: {error}"))?
    .ok_or("Sweep query missed the box")?;
    assert!(hit.0 > 0. && hit.0 < 0.2);
    assert!(hit.1.iter().all(|value| value.is_finite()));
    assert!(
        sweep_query(
            &sphere,
            &sphere_start,
            &box_shape,
            &first,
            [0., 0., 0.],
            10.,
            0.,
        )
        .is_err()
    );
    Ok(())
}

/// Verify mesh, box and combined mass properties.
fn mass_properties() -> Result<(), String> {
    let box_props = mass_properties::calculate_box_mass_properties([1., 2., 3.], 12.)
        .map_err(|error| format!("Box mass properties: {error}"))?;
    assert!(close(box_props.volume, 48., 1e-12));
    assert!(close(box_props.inertia_tensor[0][0], 52., 1e-9));
    assert!(close(box_props.inertia_tensor[1][1], 40., 1e-9));
    assert!(close(box_props.inertia_tensor[2][2], 20., 1e-9));

    let vertices = vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    let triangles = vec![[1, 2, 3]];
    let (volume, center) =
        mass_properties::calculate_volume_and_center_of_mass(&vertices, &triangles)
            .map_err(|error| format!("Mesh volume: {error}"))?;
    assert!(close(volume, 1. / 6., 1e-12));
    assert!(close(center[0], 0.25, 1e-12));
    assert!(close(center[1], 0.25, 1e-12));
    assert!(close(center[2], 0.25, 1e-12));
    let mesh = mass_properties::calculate_mass_properties(&vertices, &triangles, 1.)
        .map_err(|error| format!("Mesh mass properties: {error}"))?;
    assert!(close(mesh.mass, 1., 1e-12));
    assert!(close(mesh.volume, 1. / 6., 1e-12));
    assert!(mesh.inertia_tensor[0][0] > 0.);
    assert!(close(
        mesh.inertia_tensor[0][1],
        mesh.inertia_tensor[1][0],
        1e-12
    ));

    let first = mass_properties::calculate_box_mass_properties([1.; 3], 1.)
        .map_err(|error| format!("Box mass properties: {error}"))?;
    let mut second = mass_properties::calculate_box_mass_properties([1.; 3], 3.)
        .map_err(|error| format!("Box mass properties: {error}"))?;
    second.center_of_mass = [2., 0., 0.];
    let combined = mass_properties::combine(&[first, second])
        .map_err(|error| format!("Combine mass properties: {error}"))?;
    assert!(close(combined.mass, 4., 1e-12));
    assert!(close(combined.center_of_mass[0], 1.5, 1e-12));
    assert!(close(combined.inertia_tensor[0][0], 2. / 3. + 2., 1e-9));
    assert!(close(
        combined.inertia_tensor[1][1],
        2. / 3. + 2. + 3.,
        1e-9
    ));
    assert!(mass_properties::combine(&[]).is_err());
    assert!(mass_properties::calculate_box_mass_properties([1.; 3], 0.).is_err());
    assert!(mass_properties::calculate_volume_and_center_of_mass(&[], &[]).is_err());

    let rotation = FQuat([
        0.,
        0.,
        (std::f64::consts::FRAC_PI_4).sin(),
        (std::f64::consts::FRAC_PI_4).cos(),
    ]);
    let mut rotated = mass_properties::FMassProperties {
        rotation_of_mass: rotation,
        inertia_tensor: [[1., 0., 0.], [0., 2., 0.], [0., 0., 3.]],
        ..Default::default()
    };
    mass_properties::transform_to_local_space(&mut rotated)
        .map_err(|error| format!("Transform mass to local: {error}"))?;
    assert!(close(rotated.inertia_tensor[0][0], 2., 1e-9));
    assert!(close(rotated.inertia_tensor[1][1], 1., 1e-9));
    assert!(close(rotated.inertia_tensor[2][2], 3., 1e-9));
    Ok(())
}

/// Verify kinematic target state transitions and equality.
fn kinematic_targets() -> Result<(), String> {
    let mut target = FKinematicTarget::default();
    assert_eq!(target.get_mode(), EKinematicTargetMode::None);
    assert!(!target.is_set());
    let pose = make_pose([2., 0., 0.]);
    let position_target = FKinematicTarget::make_position_target(&pose);
    assert!(position_target.is_set());
    assert!(position_target.is_equal(&FKinematicTarget::new_position([2., 0., 0.], pose.rotation)));
    assert!(close(
        position_target.get_transform().translation[0],
        2.,
        1e-12
    ));
    target.set_target_mode(&pose);
    assert!(target.is_set());
    assert!(close(target.get_position()[0], 2., 1e-12));
    assert!(target.is_nearly_equal(&position_target, 1e-9));
    target.set_velocity_mode();
    assert_eq!(target.get_mode(), EKinematicTargetMode::Velocity);
    target.clear();
    assert_eq!(target.get_mode(), EKinematicTargetMode::None);
    assert!(!target.is_set());
    target.copy_from(&position_target);
    assert!(target.is_equal(&position_target));
    Ok(())
}

/// Verify solver base timing, gravity and pause bookkeeping.
fn solver_base() -> Result<(), String> {
    let mut solver = FPhysicsSolverBase::new("TestSolver".into());
    assert_eq!(solver.get_solver_name(), "TestSolver");
    assert!(close(solver.get_time_step(), 1. / 60., 1e-12));
    assert!(close(solver.get_gravity()[2], -980., 1e-12));
    assert_eq!(solver.get_time(), 0.);
    assert_eq!(solver.get_step(), 0);
    solver
        .advance(0.5)
        .map_err(|error| format!("Advance solver: {error}"))?;
    assert!(close(solver.get_time(), 0.5, 1e-12));
    assert_eq!(solver.get_step(), 1);
    solver.set_paused(true);
    solver
        .advance(0.5)
        .map_err(|error| format!("Advance paused solver: {error}"))?;
    assert!(close(solver.get_time(), 0.5, 1e-12));
    assert_eq!(solver.get_step(), 1);
    solver.set_paused(false);
    solver
        .advance_fixed()
        .map_err(|error| format!("Advance fixed solver: {error}"))?;
    assert_eq!(solver.get_step(), 2);
    assert!(close(solver.get_time(), 0.5 + 1. / 60., 1e-12));
    solver
        .set_time_step(0.01)
        .map_err(|error| format!("Set solver time step: {error}"))?;
    solver
        .set_gravity([0., 0., -10.])
        .map_err(|error| format!("Set solver gravity: {error}"))?;
    assert!(close(solver.get_time_step(), 0.01, 1e-12));
    assert!(close(solver.get_gravity()[2], -10., 1e-12));
    assert!(solver.set_time_step(0.).is_err());
    assert!(solver.advance(0.).is_err());
    solver.reset();
    assert_eq!(solver.get_step(), 0);
    assert!(!solver.is_paused());
    Ok(())
}

/// Run all spatial, query, mass, kinematic and solver unit checks.
pub fn run() -> Result<(), String> {
    spatial_collection().map_err(|error| format!("Spatial collection: {error}"))?;
    geometry_queries().map_err(|error| format!("Geometry queries: {error}"))?;
    mass_properties().map_err(|error| format!("Mass properties: {error}"))?;
    kinematic_targets().map_err(|error| format!("Kinematic targets: {error}"))?;
    solver_base().map_err(|error| format!("Physics solver base: {error}"))?;
    Ok(())
}
