use chaos::FCollisionShape;
use chaos::collision_constraint_allocator::FCollisionConstraintAllocator;
use chaos::particle_handle::FPBDRigidParticles;
use chaos::particle_pair_mid_phase::FParticlePairMidPhase;
use chaos::pbd_collision_constraints::FPBDCollisionConstraints;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Build the identity quaternion.
fn identity() -> ue_core::transform::FQuat {
    ue_core::transform::FQuat([0., 0., 0., 1.])
}

/// Build two overlapping dynamic spheres.
fn overlapping_spheres() -> Result<FPBDRigidParticles, String> {
    let shape = FCollisionShape::sphere(0.5).map_err(|error| format!("Build sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add particle: {error}"))?;
    particles
        .add_dynamic(shape, 1., [0.8, 0., 0.], identity())
        .map_err(|error| format!("Add particle: {error}"))?;
    Ok(particles)
}

/// Verify sequential impulse collision solving and restitution.
fn collision_solver() -> Result<(), String> {
    let mut particles = overlapping_spheres()?;
    let mut constraints = FPBDCollisionConstraints::new();
    let index = constraints
        .add_constraint(0, 1, [1., 0., 0.], [0.4, 0., 0.], -0.2)
        .map_err(|error| format!("Add collision: {error}"))?;
    assert_eq!(index, 0);
    assert_eq!(constraints.num_constraints(), 1);
    let constraint = constraints
        .get_constraint(0)
        .map_err(|error| format!("Get collision: {error}"))?;
    assert!(close(constraint.get_phi(), -0.2, 1e-12));
    assert_eq!(constraint.get_particle(0)?, 0);
    assert_eq!(constraint.get_particle(1)?, 1);
    assert!(close(constraint.get_normal()[0], 1., 1e-12));
    constraints
        .solve(&mut particles, 0.1, 4)
        .map_err(|error| format!("Solve collisions: {error}"))?;
    let first = particles.get(0).ok_or("Missing first particle")?;
    let second = particles.get(1).ok_or("Missing second particle")?;
    assert!(second.position[0] - first.position[0] > 0.98);
    let relative = [
        second.linear_velocity[0] - first.linear_velocity[0],
        second.linear_velocity[1] - first.linear_velocity[1],
        second.linear_velocity[2] - first.linear_velocity[2],
    ];
    assert!(relative[0] >= -1e-6);

    let mut bouncing = overlapping_spheres()?;
    bouncing
        .get_mut(0)
        .ok_or("Missing bouncing first")?
        .linear_velocity = [1., 0., 0.];
    bouncing
        .get_mut(1)
        .ok_or("Missing bouncing second")?
        .linear_velocity = [-1., 0., 0.];
    let mut with_restitution = FPBDCollisionConstraints::new();
    with_restitution
        .add_constraint(0, 1, [1., 0., 0.], [0.4, 0., 0.], -0.01)
        .map_err(|error| format!("Add restitution: {error}"))?;
    let mut instance = *with_restitution
        .get_constraint(0)
        .map_err(|error| format!("Get restitution: {error}"))?;
    instance.restitution = 1.;
    let mut configured = FPBDCollisionConstraints::new();
    configured.add_constraint_instance(instance);
    configured
        .solve(&mut bouncing, 0.1, 1)
        .map_err(|error| format!("Solve restitution: {error}"))?;
    let first_velocity = bouncing.get(0).ok_or("Missing first")?.linear_velocity;
    let second_velocity = bouncing.get(1).ok_or("Missing second")?.linear_velocity;
    assert!(close(second_velocity[0] - first_velocity[0], 2., 1e-6));

    assert!(
        FPBDCollisionConstraints::new()
            .add_constraint(0, 1, [0., 0., 0.], [0., 0., 0.], 0.)
            .is_err()
    );
    assert!(
        FPBDCollisionConstraints::new()
            .add_constraint(0, 0, [1., 0., 0.], [0., 0., 0.], 0.)
            .is_err()
    );
    assert!(constraints.solve(&mut particles, 0., 1).is_err());
    assert!(constraints.get_constraint(9).is_err());
    Ok(())
}

/// Verify mid-phase detection, constraint allocation and pair controls.
fn mid_phase_allocator() -> Result<(), String> {
    let particles = overlapping_spheres()?;
    let mut allocator = FCollisionConstraintAllocator::new();
    let pair = allocator
        .add_pair(0, 1)
        .map_err(|error| format!("Add mid-phase pair: {error}"))?;
    assert_eq!(pair, 0);
    assert_eq!(allocator.num_pairs(), 1);
    let added = allocator
        .generate_constraints(&particles)
        .map_err(|error| format!("Generate constraints: {error}"))?;
    assert_eq!(added, 1);
    assert_eq!(allocator.constraints().num_constraints(), 1);
    let constraint = allocator
        .constraints()
        .get_constraint(0)
        .map_err(|error| format!("Get generated constraint: {error}"))?;
    assert!(constraint.get_phi() < 0.);
    assert!(allocator.get_pair(0).is_ok());
    assert!(allocator.get_pair(9).is_err());

    let mut separated = overlapping_spheres()?;
    separated
        .get_mut(1)
        .ok_or("Missing separated particle")?
        .position = [3., 0., 0.];
    separated
        .update_bounds()
        .map_err(|error| format!("Update separated bounds: {error}"))?;
    let added = allocator
        .generate_constraints(&separated)
        .map_err(|error| format!("Generate separated constraints: {error}"))?;
    assert_eq!(added, 0);

    let mut pair =
        FParticlePairMidPhase::new(0, 1).map_err(|error| format!("Build pair: {error}"))?;
    assert_eq!(pair.get_particle(0)?, 0);
    assert_eq!(pair.get_particles(), [0, 1]);
    assert!(pair.is_enabled());
    let contact = pair
        .update_contact(&particles)
        .map_err(|error| format!("Update pair: {error}"))?;
    assert!(contact.is_some());
    assert!(pair.get_last_separation() < 0.);
    pair.set_enabled(false);
    assert!(
        pair.update_contact(&particles)
            .map_err(|error| format!("Update disabled pair: {error}"))?
            .is_none()
    );
    assert!(FParticlePairMidPhase::new(0, 0).is_err());
    assert!(pair.get_particle(2).is_err());

    let mut allocator = FCollisionConstraintAllocator::new();
    allocator
        .add_pair(0, 1)
        .map_err(|error| format!("Add solve pair: {error}"))?;
    let mut balls = overlapping_spheres()?;
    allocator
        .generate_constraints(&balls)
        .map_err(|error| format!("Generate solve constraints: {error}"))?;
    allocator
        .solve(&mut balls, 0.1, 2)
        .map_err(|error| format!("Solve allocated constraints: {error}"))?;
    let first = balls.get(0).ok_or("Missing first")?;
    let second = balls.get(1).ok_or("Missing second")?;
    assert!(second.position[0] - first.position[0] > 0.8);
    allocator.clear_constraints();
    assert_eq!(allocator.constraints().num_constraints(), 0);
    Ok(())
}

/// Run all collision constraint and mid-phase unit checks.
pub fn run() -> Result<(), String> {
    collision_solver().map_err(|error| format!("Collision solver: {error}"))?;
    mid_phase_allocator().map_err(|error| format!("Mid-phase allocator: {error}"))?;
    Ok(())
}
