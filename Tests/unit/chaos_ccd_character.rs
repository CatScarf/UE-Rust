use chaos::FCollisionShape;
use chaos::ccd_utilities::{FCCDConstraint, FCCDHelpers, FCCDManager, FCCDParticle};
use chaos::character_ground_constraint::FCharacterGroundConstraint;
use chaos::character_ground_constraint_solver::FCharacterGroundConstraintSolver;
use chaos::collision_filter_data::{
    EFilterFlags, FQueryFilterData, FShapeFilterBuilder, FShapeFilterData, FShapeUnionFilterData,
};
use chaos::particle_handle::FPBDRigidParticles;
use ue_core::transform::FQuat;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Build the identity quaternion.
fn identity() -> FQuat {
    FQuat([0., 0., 0., 1.])
}

/// Verify CCD threshold helpers and time-of-impact transforms.
fn ccd_helpers() -> Result<(), String> {
    let rotation = identity();
    assert!(FCCDHelpers::delta_exceeds_threshold(
        [1., 1., 1.],
        [2., 0., 0.],
        rotation
    ));
    assert!(!FCCDHelpers::delta_exceeds_threshold(
        [1., 1., 1.],
        [0.5, -1., 0.],
        rotation
    ));
    let (exceeds, local, threshold, difference) =
        FCCDHelpers::delta_exceeds_threshold_single([1., 2., 3.], [0., -3., 4.], rotation);
    assert!(exceeds);
    assert_eq!(local, [0., 3., 4.]);
    assert_eq!(threshold, [1., 2., 3.]);
    assert_eq!(difference, [-1., 1., 1.]);
    let (pair_exceeds, _, _, _) = FCCDHelpers::delta_exceeds_threshold_pair(
        [0.5, 0.5, 0.5],
        [0.5, 0.5, 0.5],
        [1., 0., 0.],
        [0., 0., 0.],
        rotation,
        rotation,
    );
    assert!(!pair_exceeds);
    let (pair_exceeds, _, _, _) = FCCDHelpers::delta_exceeds_threshold_pair(
        [0.5, 0.5, 0.5],
        [0.5, 0.5, 0.5],
        [2., 0., 0.],
        [0., 0., 0.],
        rotation,
        rotation,
    );
    assert!(pair_exceeds);

    let shape =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build CCD sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    let index = particles
        .add_dynamic(shape, 1., [1., 0., 0.], identity())
        .map_err(|error| format!("Add CCD sphere: {error}"))?;
    if let Some(particle) = particles.get_mut(index) {
        particle.linear_velocity = [2., 0., 0.];
    }
    let transform = {
        let particle = particles.get(index).ok_or("Missing CCD sphere")?;
        FCCDHelpers::get_particle_transform_at_toi(particle, 0.25, 1.)
    };
    assert!(close(transform.translation[0], -0.5, 1e-12));
    assert_eq!(transform.rotation.0, identity().0);
    Ok(())
}

/// Verify CCD constraint construction, sweep application and projection.
fn ccd_manager() -> Result<(), String> {
    let shape =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build CCD sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    particles
        .add_dynamic(shape.clone(), 1., [2., 0., 0.], identity())
        .map_err(|error| format!("Add CCD particle: {error}"))?;
    particles
        .add_dynamic(shape, 1., [-1., 0., 0.], identity())
        .map_err(|error| format!("Add CCD particle: {error}"))?;
    if let Some(particle) = particles.get_mut(0) {
        particle.linear_velocity = [2., 0., 0.];
    }
    if let Some(particle) = particles.get_mut(1) {
        particle.linear_velocity = [-2., 0., 0.];
    }
    assert!(FCCDConstraint::new(0, 1, 1.5, [1., 0., 0.]).is_err());
    assert!(FCCDConstraint::new(0, 1, 0.5, [0., 0., 0.]).is_err());
    let constraint = FCCDConstraint::new(0, 1, 0.25, [2., 0., 0.])
        .map_err(|error| format!("Build CCD constraint: {error}"))?;
    assert!(close(constraint.normal[0], 1., 1e-12));
    assert_eq!(constraint.get_fast_moving_kinematic_index(), -1);
    let mut constraints = vec![constraint];
    let mut manager = FCCDManager::new();
    manager
        .apply_ccd(&mut particles, &mut constraints, 1.)
        .map_err(|error| format!("Apply CCD: {error}"))?;
    let first = particles.get(0).ok_or("Missing CCD particle")?;
    let second = particles.get(1).ok_or("Missing CCD particle")?;
    assert!(close(first.position[0], 0.5, 1e-9));
    assert!(close(second.position[0], 0.5, 1e-9));
    assert!(close(first.linear_velocity[0], 0., 1e-9));
    assert!(close(second.linear_velocity[0], 0., 1e-9));
    assert_eq!(constraints[0].processed_count, 1);
    assert!(close(constraints[0].net_impulse[0], 2., 1e-9));
    manager
        .project_ccd(&mut particles, &constraints)
        .map_err(|error| format!("Project CCD: {error}"))?;
    assert_eq!(constraints[0].processed_count, 1);
    let mut missing = vec![
        FCCDConstraint::new(0, 9, 0.5, [1., 0., 0.])
            .map_err(|error| format!("Build missing CCD: {error}"))?,
    ];
    assert!(manager.apply_ccd(&mut particles, &mut missing, 1.).is_err());
    let mut particle_record = FCCDParticle::new(0);
    particle_record.add_overlapping_dynamic_particle(1);
    particle_record.add_overlapping_dynamic_particle(1);
    particle_record.add_constraint(2);
    particle_record.add_constraint(2);
    assert_eq!(particle_record.overlapping_dynamic_particles, vec![1]);
    assert_eq!(particle_record.attached_constraints, vec![2]);
    Ok(())
}

/// Verify collision filter channel and mask logic.
fn collision_filters() -> Result<(), String> {
    let mut legacy = chaos::collision_filter_data::FCollisionFilterData::default();
    assert!(!legacy.has_flag(EFilterFlags::SimpleCollision));
    legacy.word3 = EFilterFlags::SimpleCollision.bits();
    assert!(legacy.has_flag(EFilterFlags::SimpleCollision));
    assert!(!legacy.has_flag(EFilterFlags::ComplexCollision));

    let first = FShapeFilterBuilder::new(FShapeFilterData::default())
        .set_collision_channel_index(3)
        .set_block_channel_mask(1 << 4)
        .set_filter_flags(EFilterFlags::SimpleCollision)
        .build();
    let second = FShapeFilterBuilder::new(FShapeFilterData::default())
        .set_collision_channel_index(4)
        .set_block_channel_mask(1 << 3)
        .build();
    assert!(first.is_valid());
    assert!(first.is_sim_valid());
    assert_eq!(first.get_collision_channel_index(), 3);
    assert!(first.get_collision_channel_mask() & (1 << 3) != 0);
    assert_eq!(
        first.narrow_filter(&second),
        chaos::collision_filter_data::ENarrowFilterResult::Block
    );
    let mut other = second;
    other.block_channels = 0;
    assert_eq!(
        first.narrow_filter(&other),
        chaos::collision_filter_data::ENarrowFilterResult::None
    );
    assert_eq!(
        FShapeFilterBuilder::build_block_all(EFilterFlags::All).get_block_channels(),
        u64::MAX
    );

    let query = FQueryFilterData::new_channel(1 << 3, 1 << 4, 4, 0, EFilterFlags::SimpleCollision);
    assert!(query.is_valid());
    assert_eq!(query.get_collision_channel_index(), 4);
    assert!(query.is_collision_channel_set(4));
    assert_eq!(
        query.narrow_filter(&first),
        chaos::collision_filter_data::ENarrowFilterResult::Block
    );
    let mut overlap_shape = first;
    overlap_shape.block_channels = 0;
    overlap_shape.overlap_channels = 1 << 4;
    let overlap_query =
        FQueryFilterData::new_channel(1 << 3, 0, 4, 0, EFilterFlags::SimpleCollision);
    assert_eq!(
        overlap_query.narrow_filter(&overlap_shape),
        chaos::collision_filter_data::ENarrowFilterResult::Overlap
    );
    let object_query = FQueryFilterData::new_object(1 << 3, true, 0, EFilterFlags::None);
    assert!(object_query.is_multi_query());
    assert_eq!(
        object_query.narrow_filter(&first),
        chaos::collision_filter_data::ENarrowFilterResult::Block
    );
    let mut union = FShapeUnionFilterData::default();
    union.combine(&first, true, true);
    let mut second_union = FShapeUnionFilterData::default();
    second_union.combine(&second, true, true);
    assert_eq!(
        union.broad_filter_union(&second_union),
        chaos::collision_filter_data::EBroadFilterResult::Accept
    );
    assert_eq!(
        union.broad_filter_query(&query),
        chaos::collision_filter_data::EBroadFilterResult::Accept
    );
    Ok(())
}

/// Verify character ground constraint setters and limits.
fn character_settings() -> Result<(), String> {
    let mut constraint = FCharacterGroundConstraint::new(0, Some(1));
    constraint
        .set_ground_normal([0., 0., 2.])
        .map_err(|error| format!("Set ground normal: {error}"))?;
    assert!(close(constraint.get_ground_normal()[2], 1., 1e-12));
    constraint
        .set_vertical_axis([0., 0., 1.])
        .map_err(|error| format!("Set vertical axis: {error}"))?;
    constraint
        .set_target_height(1.5)
        .map_err(|error| format!("Set target height: {error}"))?;
    assert!(close(constraint.get_target_height(), 1.5, 1e-12));
    constraint
        .set_ground_distance(0.5)
        .map_err(|error| format!("Set ground distance: {error}"))?;
    assert!(close(constraint.get_ground_distance(), 0.5, 1e-12));
    constraint
        .set_max_walkable_slope_angle(5.)
        .map_err(|error| format!("Set slope angle: {error}"))?;
    assert!(close(
        constraint.get_max_walkable_slope_angle(),
        std::f64::consts::FRAC_PI_2,
        1e-12
    ));
    constraint
        .set_cos_max_walkable_slope_angle(2.)
        .map_err(|error| format!("Set slope cosine: {error}"))?;
    assert!(close(
        constraint.get_cos_max_walkable_slope_angle(),
        1.,
        1e-12
    ));
    constraint
        .set_motion_target([1., 2., 3.], 0.5)
        .map_err(|error| format!("Set motion target: {error}"))?;
    assert_eq!(constraint.get_target_delta_position(), [1., 2., 3.]);
    assert!(close(constraint.get_target_delta_facing(), 0.5, 1e-12));
    assert!(constraint.set_ground_normal([0.; 3]).is_err());
    assert!(constraint.set_target_height(f64::NAN).is_err());
    assert!(constraint.set_radial_force_limit(-1.).is_err());
    assert!(constraint.set_ground_normal([0.; 3]).is_err());
    let defaults =
        chaos::character_ground_constraint_settings::FCharacterGroundConstraintSettings::default();
    assert!(close(defaults.assumed_on_ground_height, 2., 1e-12));
    assert!(close(defaults.radial_force_limit, 1500., 1e-12));
    Ok(())
}

/// Verify character ground vertical, radial, friction and facing impulses.
fn character_solver() -> Result<(), String> {
    let shape =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build character sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add character particle: {error}"))?;
    particles
        .add_static(shape.clone(), [0., 0., -1.], identity())
        .map_err(|error| format!("Add ground particle: {error}"))?;
    let mut constraint = FCharacterGroundConstraint::new(0, Some(1));
    constraint
        .set_target_height(1.)
        .map_err(|error| format!("Set height: {error}"))?;
    constraint
        .set_ground_distance(0.5)
        .map_err(|error| format!("Set distance: {error}"))?;
    let mut solver = FCharacterGroundConstraintSolver::new(1)
        .map_err(|error| format!("Build character solver: {error}"))?;
    solver
        .solve_constraints(&mut particles, &[constraint], 0.1)
        .map_err(|error| format!("Solve character ground: {error}"))?;
    let character = particles.get(0).ok_or("Missing character particle")?;
    assert!(character.linear_velocity[2] > 4.);
    assert!(solver.get_linear_impulse(0.1)[2] > 40.);
    let ground = particles.get(1).ok_or("Missing ground particle")?;
    assert_eq!(ground.position, [0., 0., -1.]);

    let mut airborne = FCharacterGroundConstraint::new(0, Some(1));
    airborne
        .set_ground_distance(5.)
        .map_err(|error| format!("Set airborne distance: {error}"))?;
    solver.reset();
    solver
        .solve_constraints(&mut particles, &[airborne], 0.1)
        .map_err(|error| format!("Solve airborne: {error}"))?;
    assert_eq!(solver.get_linear_impulse(0.1), [0.; 3]);

    let mut radial_particles = FPBDRigidParticles::new();
    radial_particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add radial particle: {error}"))?;
    let mut radial = FCharacterGroundConstraint::new(0, None);
    radial
        .set_ground_distance(0.)
        .map_err(|error| format!("Set radial distance: {error}"))?;
    radial
        .set_target_height(0.)
        .map_err(|error| format!("Set radial height: {error}"))?;
    radial
        .set_target_delta_position([10., 0., 0.])
        .map_err(|error| format!("Set radial target: {error}"))?;
    radial
        .set_radial_force_limit(100.)
        .map_err(|error| format!("Set radial limit: {error}"))?;
    solver.reset();
    solver
        .solve_constraints(&mut radial_particles, &[radial], 0.1)
        .map_err(|error| format!("Solve radial: {error}"))?;
    let radial_particle = radial_particles.get(0).ok_or("Missing radial particle")?;
    assert!(close(radial_particle.linear_velocity[0], 10., 1e-6));

    let mut slope = FCharacterGroundConstraint::new(0, None);
    slope
        .set_ground_normal([1., 0., 0.])
        .map_err(|error| format!("Set slope normal: {error}"))?;
    slope
        .set_ground_distance(0.)
        .map_err(|error| format!("Set slope distance: {error}"))?;
    slope
        .set_target_height(0.)
        .map_err(|error| format!("Set slope height: {error}"))?;
    slope
        .set_target_delta_position([0., 10., 0.])
        .map_err(|error| format!("Set slope target: {error}"))?;
    slope
        .set_friction_force_limit(10.)
        .map_err(|error| format!("Set friction limit: {error}"))?;
    let mut slope_particles = FPBDRigidParticles::new();
    slope_particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add slope particle: {error}"))?;
    solver.reset();
    solver
        .solve_constraints(&mut slope_particles, &[slope], 0.1)
        .map_err(|error| format!("Solve slope: {error}"))?;
    let slope_particle = slope_particles.get(0).ok_or("Missing slope particle")?;
    assert!(close(slope_particle.linear_velocity[1], 1., 1e-6));

    let mut turning_particles = FPBDRigidParticles::new();
    turning_particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add turning particle: {error}"))?;
    let mut turning = FCharacterGroundConstraint::new(0, None);
    turning
        .set_ground_distance(0.)
        .map_err(|error| format!("Set turning distance: {error}"))?;
    turning
        .set_target_height(0.)
        .map_err(|error| format!("Set turning height: {error}"))?;
    turning
        .set_target_delta_facing(1.)
        .map_err(|error| format!("Set facing target: {error}"))?;
    turning
        .set_twist_torque_limit(1000.)
        .map_err(|error| format!("Set twist limit: {error}"))?;
    solver.reset();
    solver
        .solve_constraints(&mut turning_particles, &[turning], 1.)
        .map_err(|error| format!("Solve turning: {error}"))?;
    let turning_particle = turning_particles.get(0).ok_or("Missing turning particle")?;
    assert!(close(turning_particle.angular_velocity[2], 1., 1e-6));
    assert!(solver.get_angular_impulse(1.)[2] > 0.);

    assert!(FCharacterGroundConstraintSolver::new(0).is_err());
    assert!(solver.solve_constraints(&mut particles, &[], 0.).is_err());
    let missing = FCharacterGroundConstraint::new(9, None);
    let mut empty = FPBDRigidParticles::new();
    assert!(
        solver
            .solve_constraints(&mut empty, &[missing], 0.1)
            .is_err()
    );
    assert_eq!(solver.get_linear_impulse(0.), [0.; 3]);
    Ok(())
}

/// Run all CCD, character ground and filter unit checks.
pub fn run() -> Result<(), String> {
    ccd_helpers().map_err(|error| format!("CCD helpers: {error}"))?;
    ccd_manager().map_err(|error| format!("CCD manager: {error}"))?;
    collision_filters().map_err(|error| format!("Collision filters: {error}"))?;
    character_settings().map_err(|error| format!("Character settings: {error}"))?;
    character_solver().map_err(|error| format!("Character solver: {error}"))?;
    Ok(())
}
