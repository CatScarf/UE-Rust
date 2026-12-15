use chaos::collision_one_shot_manifolds::collide;
use chaos::island_manager::FPBDIslandManager;
use chaos::particle_handle::FPBDRigidParticles;
use chaos::pbd_rigids_evolution::FPBDRigidsEvolution;
use chaos::{FCollisionShape, FContactPointManifold, FConvex};
use ue_core::transform::{FQuat, FTransform};

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Build an unrotated rigid pose at one translation.
fn pose(position: [f64; 3]) -> FTransform {
    FTransform {
        rotation: FQuat([0., 0., 0., 1.]),
        translation: position,
        scale: [1.; 3],
    }
}

/// Build a rigid pose with an explicit rotation quaternion.
fn rotated_pose(position: [f64; 3], rotation: FQuat) -> FTransform {
    FTransform {
        rotation,
        translation: position,
        scale: [1.; 3],
    }
}

/// Require a collision result to contain a manifold and label failures.
fn expect_manifold(
    shape_a: &FCollisionShape,
    pose_a: &FTransform,
    shape_b: &FCollisionShape,
    pose_b: &FTransform,
    label: &str,
) -> Result<FContactPointManifold, String> {
    collide(shape_a, pose_a, shape_b, pose_b)
        .map_err(|error| format!("{label} collision failed: {error}"))?
        .ok_or_else(|| format!("{label} produced no manifold"))
}

/// Verify box-box clipping, separation and symmetry.
fn box_box_manifolds() -> Result<(), String> {
    let box_shape = FCollisionShape::box_shape([1., 1., 1.])
        .map_err(|error| format!("Build box shape: {error}"))?;
    let touching = expect_manifold(
        &box_shape,
        &pose([0., 0., 0.]),
        &box_shape,
        &pose([0., 0., 2.]),
        "touching boxes",
    )?;
    assert_eq!(touching.points.len(), 4);
    assert!(close(touching.normal[2], 1., 1e-9));
    assert!(touching.normal[0].abs() < 1e-9);
    for point in &touching.points {
        assert!(point.separation.abs() < 1e-9);
        assert!(close(point.location[2], 1., 1e-9));
        assert!(close(point.location[0].abs(), 1., 1e-9));
    }

    let overlap = expect_manifold(
        &box_shape,
        &pose([0., 0., 0.]),
        &box_shape,
        &pose([0., 0., 1.5]),
        "overlapping boxes",
    )?;
    assert_eq!(overlap.points.len(), 4);
    assert!(close(overlap.normal[2], 1., 1e-9));
    for point in &overlap.points {
        assert!(close(point.separation, -0.5, 1e-9));
        assert!(close(point.location[2], 0.75, 1e-9));
    }
    assert!(close(overlap.penetration(), 0.5, 1e-9));

    let reversed = expect_manifold(
        &box_shape,
        &pose([0., 0., 1.5]),
        &box_shape,
        &pose([0., 0., 0.]),
        "reversed boxes",
    )?;
    assert!(close(reversed.normal[2], -1., 1e-9));
    assert_eq!(reversed.points.len(), 4);
    for point in &reversed.points {
        assert!(close(point.separation, -0.5, 1e-9));
    }

    let deep = expect_manifold(
        &box_shape,
        &pose([0., 0., 0.]),
        &box_shape,
        &pose([0., 0., 0.5]),
        "deep boxes",
    )?;
    assert!(close(deep.normal[2], 1., 1e-9));
    assert_eq!(deep.points.len(), 4);
    for point in &deep.points {
        assert!(close(point.separation, -1.5, 1e-9));
    }

    let missing = collide(
        &box_shape,
        &pose([0., 0., 0.]),
        &box_shape,
        &pose([0., 0., 2.1]),
    )
    .map_err(|error| format!("Separated boxes failed: {error}"))?;
    assert!(missing.is_none());

    let angle = std::f64::consts::FRAC_1_SQRT_2;
    let rotated = expect_manifold(
        &box_shape,
        &pose([0., 0., 0.]),
        &box_shape,
        &rotated_pose([1.7, 0., 0.], FQuat([0., 0., angle, angle])),
        "rotated boxes",
    )?;
    assert!(rotated.normal[0] > 0.9);
    assert!(!rotated.points.is_empty());
    assert!(rotated.penetration() > 0.);
    Ok(())
}

/// Verify sphere, capsule and convex primitive manifolds.
fn primitive_manifolds() -> Result<(), String> {
    let sphere = FCollisionShape::sphere(1.).map_err(|error| format!("Build sphere: {error}"))?;
    let half_sphere =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build half sphere: {error}"))?;
    let other = chaos::collision_one_shot_manifolds::collide(
        &sphere,
        &pose([0., 0., 0.]),
        &sphere,
        &pose([1.5, 0., 0.]),
    )
    .map_err(|error| format!("Sphere pair failed: {error}"))?
    .ok_or("Sphere pair missed")?;
    assert!(close(other.normal[0], 1., 1e-12));
    assert!(close(other.points[0].separation, -0.5, 1e-12));
    assert!(close(other.points[0].location[0], 0.75, 1e-12));

    let box_shape = FCollisionShape::box_shape([1., 1., 1.])
        .map_err(|error| format!("Build box shape: {error}"))?;
    let sphere_box = expect_manifold(
        &sphere,
        &pose([1.5, 0., 0.]),
        &box_shape,
        &pose([0., 0., 0.]),
        "sphere box",
    )?;
    assert!(close(sphere_box.normal[0], -1., 1e-12));
    assert!(close(sphere_box.points[0].separation, -0.5, 1e-12));
    assert!(close(sphere_box.points[0].location[0], 0.75, 1e-12));

    let reversed = expect_manifold(
        &box_shape,
        &pose([0., 0., 0.]),
        &sphere,
        &pose([1.5, 0., 0.]),
        "reversed sphere box",
    )?;
    assert!(close(reversed.normal[0], 1., 1e-12));
    assert!(close(reversed.points[0].separation, -0.5, 1e-12));
    let missing = collide(
        &sphere,
        &pose([2.5, 0., 0.]),
        &box_shape,
        &pose([0., 0., 0.]),
    )
    .map_err(|error| format!("Separated sphere box failed: {error}"))?;
    assert!(missing.is_none());

    let inside = expect_manifold(
        &half_sphere,
        &pose([0.5, 0., 0.]),
        &box_shape,
        &pose([0., 0., 0.]),
        "sphere inside box",
    )?;
    assert!(close(inside.normal[0], -1., 1e-12));
    assert!(close(inside.points[0].separation, -1., 1e-12));
    assert!(close(inside.points[0].location[0], 1., 1e-12));

    let capsule =
        FCollisionShape::capsule(1., 2.).map_err(|error| format!("Build capsule: {error}"))?;
    let sphere_capsule = expect_manifold(
        &half_sphere,
        &pose([1.2, 0., 0.]),
        &capsule,
        &pose([0., 0., 0.]),
        "sphere capsule",
    )?;
    assert!(close(sphere_capsule.normal[0], -1., 1e-12));
    assert!(close(sphere_capsule.points[0].separation, -0.3, 1e-12));
    let reverse_capsule = expect_manifold(
        &capsule,
        &pose([0., 0., 0.]),
        &half_sphere,
        &pose([1.2, 0., 0.]),
        "reversed sphere capsule",
    )?;
    assert!(close(reverse_capsule.normal[0], 1., 1e-12));
    assert!(close(reverse_capsule.points[0].separation, -0.3, 1e-12));

    let other_capsule = expect_manifold(
        &capsule,
        &pose([0., 0., 0.]),
        &capsule,
        &pose([1.5, 0., 0.]),
        "capsule pair",
    )?;
    assert!(close(other_capsule.normal[0], 1., 1e-12));
    assert!(close(other_capsule.points[0].separation, -0.5, 1e-12));
    let capsule_miss = collide(
        &capsule,
        &pose([0., 0., 0.]),
        &capsule,
        &pose([2.1, 0., 0.]),
    )
    .map_err(|error| format!("Separated capsules failed: {error}"))?;
    assert!(capsule_miss.is_none());
    Ok(())
}

/// Verify capsule-box, capsule-convex and convex-convex manifolds.
fn convex_manifolds() -> Result<(), String> {
    let half_height = 1.5;
    let capsule = FCollisionShape::capsule(0.5, half_height)
        .map_err(|error| format!("Build capsule: {error}"))?;
    let angle = std::f64::consts::FRAC_1_SQRT_2;
    let horizontal = FQuat([0., angle, 0., angle]);
    let floor = FCollisionShape::box_shape([5., 5., 0.5])
        .map_err(|error| format!("Build floor shape: {error}"))?;
    let capsule_box = expect_manifold(
        &capsule,
        &rotated_pose([0., 0., 0.3], horizontal),
        &floor,
        &pose([0., 0., -0.5]),
        "capsule box",
    )?;
    assert!(close(capsule_box.normal[2], -1., 1e-9));
    assert!(capsule_box.points.len() >= 2);
    for point in &capsule_box.points {
        assert!(close(point.separation, -0.2, 1e-6));
    }
    let reversed_box = expect_manifold(
        &floor,
        &pose([0., 0., -0.5]),
        &capsule,
        &rotated_pose([0., 0., 0.3], horizontal),
        "reversed capsule box",
    )?;
    assert!(close(reversed_box.normal[2], 1., 1e-9));
    for point in &reversed_box.points {
        assert!(close(point.separation, -0.2, 1e-6));
    }
    let capsule_miss = collide(
        &capsule,
        &rotated_pose([0., 0., 0.8], horizontal),
        &floor,
        &pose([0., 0., -0.5]),
    )
    .map_err(|error| format!("Separated capsule box failed: {error}"))?;
    assert!(capsule_miss.is_none());

    let hull =
        FConvex::from_box([1., 1., 1.]).map_err(|error| format!("Build cube hull: {error}"))?;
    assert_eq!(hull.faces().len(), 6);
    assert_eq!(hull.edges().len(), 12);
    assert!(close(hull.volume(), 8., 1e-12));
    assert_eq!(hull.support([1., 0., 0.]), Some([1., 1., 1.]));
    assert!(hull.contains([0.5, 0.5, 0.5]));
    assert!(!hull.contains([1.5, 0., 0.]));
    assert_eq!(hull.closest_point([2., 0., 0.]), Some([1., 0., 0.]));
    let (center, inertia) = hull
        .mass_properties(12.)
        .ok_or("Missing cube mass properties")?;
    assert!(center.iter().all(|value| value.abs() < 1e-12));
    assert!(close(inertia[0][0], 8., 1e-10));
    assert!(close(inertia[1][1], 8., 1e-10));
    assert!(close(inertia[2][2], 8., 1e-10));

    let convex = FCollisionShape::convex(hull.clone());
    let capsule_convex = expect_manifold(
        &capsule,
        &pose([1.4, 0., 0.]),
        &convex,
        &pose([0., 0., 0.]),
        "capsule convex",
    )?;
    assert!(close(capsule_convex.normal[0], -1., 1e-6));
    assert!(close(capsule_convex.points[0].separation, -0.1, 1e-6));
    let convex_miss = collide(&capsule, &pose([2., 0., 0.]), &convex, &pose([0., 0., 0.]))
        .map_err(|error| format!("Separated capsule convex failed: {error}"))?;
    assert!(convex_miss.is_none());

    let cloud = {
        let mut points = Vec::new();
        for index in 0..8 {
            let point: [f64; 3] =
                std::array::from_fn(|axis| if index & (1 << axis) == 0 { -1. } else { 1. });
            points.push(point);
        }
        points
    };
    let cloud_hull = FConvex::from_point_cloud(&cloud)
        .map_err(|error| format!("Build point cloud hull: {error}"))?;
    assert!(close(cloud_hull.volume(), 8., 1e-9));
    let convex_shape = FCollisionShape::convex(cloud_hull);
    let convex_pair = expect_manifold(
        &convex_shape,
        &pose([0., 0., 0.]),
        &convex_shape,
        &pose([0., 0., 1.5]),
        "convex pair",
    )?;
    assert!(close(convex_pair.normal[2], 1., 1e-6));
    assert!(!convex_pair.points.is_empty());
    for point in &convex_pair.points {
        assert!(close(point.separation, -0.5, 1e-6));
    }
    let crossing = expect_manifold(
        &convex,
        &pose([0., 0., 0.]),
        &convex,
        &rotated_pose([1.2, 0., 0.], FQuat([0., 0., angle, angle])),
        "convex rotated pair",
    )?;
    assert!(crossing.normal[0] > 0.5);
    assert!(!crossing.points.is_empty());
    Ok(())
}

/// Verify shape construction, validation and pose rejection.
fn shape_validation() -> Result<(), String> {
    assert!(FCollisionShape::sphere(0.).is_err());
    assert!(FCollisionShape::sphere(f64::NAN).is_err());
    assert!(FCollisionShape::box_shape([1., 0., 1.]).is_err());
    assert!(FCollisionShape::box_shape([1., f64::INFINITY, 1.]).is_err());
    assert!(FCollisionShape::capsule(1., 0.5).is_err());
    let sphere = FCollisionShape::sphere(1.).map_err(|error| format!("Build sphere: {error}"))?;
    let scaled = FTransform {
        rotation: FQuat([0., 0., 0., 1.]),
        translation: [0., 0., 0.],
        scale: [2.; 3],
    };
    assert!(
        collide(&sphere, &scaled, &sphere, &pose([0.; 3])).is_err(),
        "scaled poses must be rejected"
    );
    assert!(FConvex::from_box([1., -1., 1.]).is_err());
    assert!(FConvex::from_faces(vec![[0.; 3]; 4], vec![]).is_err());
    Ok(())
}

/// Verify particle inertia, impulses, symplectic integration and sleeping states.
fn particle_integration() -> Result<(), String> {
    let sphere =
        FCollisionShape::sphere(1.).map_err(|error| format!("Build sphere shape: {error}"))?;
    let half_sphere = FCollisionShape::sphere(0.5)
        .map_err(|error| format!("Build half sphere shape: {error}"))?;
    let box_shape = FCollisionShape::box_shape([1., 2., 0.5])
        .map_err(|error| format!("Build box shape: {error}"))?;
    let identity = FQuat([0., 0., 0., 1.]);
    let mut particles = FPBDRigidParticles::new();
    assert!(particles.is_empty());
    let sphere_index = particles
        .add_dynamic(sphere, 5., [0., 0., 10.], identity)
        .map_err(|error| format!("Add dynamic sphere: {error}"))?;
    let box_index = particles
        .add_dynamic(box_shape.clone(), 12., [2., 0., 0.], identity)
        .map_err(|error| format!("Add dynamic box: {error}"))?;
    let floor = FCollisionShape::box_shape([5., 5., 0.5])
        .map_err(|error| format!("Build floor shape: {error}"))?;
    let static_index = particles
        .add_static(floor, [0., 0., -1.], identity)
        .map_err(|error| format!("Add static floor: {error}"))?;
    assert_eq!(particles.len(), 3);
    assert!(particles.get(9).is_none());

    let moving = particles
        .get(sphere_index)
        .ok_or("Missing dynamic sphere")?;
    assert!(close(moving.inverse_mass, 0.2, 1e-12));
    assert!(close(moving.inverse_inertia_local[0][0], 0.5, 1e-12));
    assert!(close(moving.inverse_inertia_local[2][2], 0.5, 1e-12));
    assert!(close(moving.bounds.min[2], 9., 1e-12));
    assert!(close(moving.bounds.max[2], 11., 1e-12));
    assert_eq!(moving.transform().translation, [0., 0., 10.]);
    assert_eq!(moving.transform().scale, [1.; 3]);
    let static_floor = particles.get(static_index).ok_or("Missing static floor")?;
    assert!(!static_floor.is_dynamic());
    assert_eq!(static_floor.bounds.min, [-5., -5., -1.5]);

    particles
        .integrate_velocities([0., 0., -10.], 0.1)
        .map_err(|error| format!("Integrate velocities: {error}"))?;
    particles
        .integrate_positions(0.1)
        .map_err(|error| format!("Integrate positions: {error}"))?;
    let moving = particles
        .get(sphere_index)
        .ok_or("Missing integrated sphere")?;
    assert!(close(moving.linear_velocity[2], -1., 1e-12));
    assert!(close(moving.position[2], 9.9, 1e-12));
    assert!(close(moving.bounds.max[2], 10.9, 1e-12));
    let static_floor = particles
        .get(static_index)
        .ok_or("Missing integrated floor")?;
    assert_eq!(static_floor.position, [0., 0., -1.]);
    assert_eq!(static_floor.linear_velocity, [0.; 3]);
    let falling_box = particles.get(box_index).ok_or("Missing falling box")?;
    assert!(close(falling_box.position[2], -0.1, 1e-12));

    let mut isolated = FPBDRigidParticles::new();
    let index = isolated
        .add_dynamic(box_shape.clone(), 12., [0., 0., 0.], identity)
        .map_err(|error| format!("Add isolated box: {error}"))?;
    let box_particle = isolated.get_mut(index).ok_or("Missing isolated box")?;
    assert!(close(
        FCollisionShape::box_shape([1., 2., 0.5])
            .map_err(|error| format!("Rebuild box shape: {error}"))?
            .inertia_tensor(12.)
            .map_err(|error| format!("Box inertia: {error}"))?[2][2],
        20.,
        1e-12
    ));
    box_particle
        .apply_impulse_at([1., 0., 0.], [0., 1., 0.])
        .map_err(|error| format!("Apply box impulse: {error}"))?;
    assert!(close(box_particle.linear_velocity[0], 1. / 12., 1e-12));
    assert!(close(box_particle.angular_velocity[2], -0.05, 1e-12));
    assert!(close(
        box_particle.velocity_at([0., 1., 0.])[0],
        1. / 12. + 0.05,
        1e-12
    ));
    box_particle.sleep();
    assert!(box_particle.sleeping);
    let sleep_position = box_particle.position;
    let mut sleep_particles = FPBDRigidParticles::new();
    let sleep_index = sleep_particles
        .add_dynamic(box_shape, 12., sleep_position, identity)
        .map_err(|error| format!("Add sleeping box: {error}"))?;
    if let Some(particle) = sleep_particles.get_mut(sleep_index) {
        particle.sleep();
        particle.linear_velocity = [1., 0., 0.];
        assert!(particle.sleeping);
    }
    sleep_particles
        .integrate_velocities([0., 0., -10.], 0.1)
        .map_err(|error| format!("Sleep velocity integration: {error}"))?;
    sleep_particles
        .integrate_positions(0.1)
        .map_err(|error| format!("Sleep position integration: {error}"))?;
    let asleep = sleep_particles
        .get(sleep_index)
        .ok_or("Missing sleeping box")?;
    assert!(close(asleep.linear_velocity[0], 1., 1e-12));
    assert_eq!(asleep.position, sleep_position);
    assert!(asleep.sleeping);
    if let Some(particle) = sleep_particles.get_mut(sleep_index) {
        particle.wake();
        particle
            .apply_impulse_at([0., 0., 1.], sleep_position)
            .map_err(|error| format!("Wake with impulse: {error}"))?;
        assert!(!particle.sleeping);
    }
    sleep_particles.wake_all();

    let mut rotating = FPBDRigidParticles::new();
    let box_shape = chaos::FCollisionShape::box_shape([1., 2., 0.5])
        .map_err(|error| format!("Build rotating box: {error}"))?;
    let rotate_index = rotating
        .add_dynamic(box_shape, 12., [0., 0., 0.], identity)
        .map_err(|error| format!("Add rotating box: {error}"))?;
    if let Some(particle) = rotating.get_mut(rotate_index) {
        particle.position = [0., 0., 0.];
        particle.angular_velocity = [0., 0., std::f64::consts::PI];
        particle
            .integrate_position(0.5)
            .map_err(|error| format!("Integrate rotation: {error}"))?;
        assert!(
            (particle.rotation.0[2].abs() - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-9,
            "unexpected rotation {:?}",
            particle.rotation.0
        );
        assert!(particle.rotation.0[3].abs() > 0.5);
    }

    let capsule = chaos::FCollisionShape::capsule(1., 2.)
        .map_err(|error| format!("Build capsule: {error}"))?;
    let inertia = capsule
        .inertia_tensor(10.)
        .map_err(|error| format!("Capsule inertia: {error}"))?;
    assert!(close(inertia[0][0], 9.1, 1e-12));
    assert!(close(inertia[1][1], 9.1, 1e-12));
    assert!(close(inertia[2][2], 4.6, 1e-12));

    let mut invalid = FPBDRigidParticles::new();
    assert!(
        invalid
            .add_dynamic(half_sphere, 0., [0.; 3], identity)
            .is_err()
    );
    assert!(
        invalid
            .add_dynamic(
                FCollisionShape::Sphere { radius: 0. },
                1.,
                [0.; 3],
                identity
            )
            .is_err()
    );
    assert!(
        invalid
            .add_dynamic(
                FCollisionShape::sphere(1.).map_err(|e| format!("Sphere: {e}"))?,
                1.,
                [f64::NAN, 0., 0.],
                identity
            )
            .is_err()
    );
    assert!(FPBDRigidParticles::new().get_mut(0).is_none());
    Ok(())
}

/// Verify island connectivity, sleep timers and waking of connected bodies.
fn sleep_island_management() -> Result<(), String> {
    let mut particles = FPBDRigidParticles::new();
    let shape =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build island sphere: {error}"))?;
    let identity = FQuat([0., 0., 0., 1.]);
    let a = particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity)
        .map_err(|error| format!("Add island particle: {error}"))?;
    let b = particles
        .add_dynamic(shape.clone(), 1., [1., 0., 0.], identity)
        .map_err(|error| format!("Add island particle: {error}"))?;
    let c = particles
        .add_dynamic(shape, 1., [2., 0., 0.], identity)
        .map_err(|error| format!("Add island particle: {error}"))?;
    let floor = FCollisionShape::box_shape([10., 10., 0.5])
        .map_err(|error| format!("Build island floor: {error}"))?;
    let floor_index = particles
        .add_static(floor, [0., 0., -1.], identity)
        .map_err(|error| format!("Add island floor: {error}"))?;
    let mut manager = FPBDIslandManager::new(0.1, 0.1, 0.5)
        .map_err(|error| format!("Build sleep manager: {error}"))?;
    assert!(close(manager.linear_threshold(), 0.1, 1e-12));
    assert!(close(manager.angular_threshold(), 0.1, 1e-12));
    assert!(close(manager.wake_delay(), 0.5, 1e-12));
    manager
        .rebuild(&particles, &[(a, b), (b, c), (a, floor_index)])
        .map_err(|error| format!("Rebuild sleep islands: {error}"))?;
    assert_eq!(manager.islands().len(), 1);
    assert_eq!(manager.islands()[0].particles, vec![a, b, c]);
    assert!(!manager.islands()[0].sleeping);
    manager
        .update(&mut particles, 0.25)
        .map_err(|error| format!("Update sleep timers: {error}"))?;
    assert!(!particles.get(a).ok_or("Missing island particle")?.sleeping);
    manager
        .update(&mut particles, 0.3)
        .map_err(|error| format!("Finish sleep timers: {error}"))?;
    for index in [a, b, c] {
        let particle = particles
            .get(index)
            .ok_or_else(|| format!("Missing island particle {index}"))?;
        assert!(particle.sleeping);
        assert_eq!(particle.linear_velocity, [0.; 3]);
        assert_eq!(particle.angular_velocity, [0.; 3]);
    }
    assert!(manager.islands()[0].sleeping);
    assert!(
        manager
            .islands()
            .iter()
            .all(|island| { island.particles.iter().all(|&index| index != floor_index) })
    );

    if let Some(particle) = particles.get_mut(b) {
        particle.wake();
        particle.linear_velocity = [1., 0., 0.];
    }
    manager
        .rebuild(&particles, &[(a, b), (b, c), (a, floor_index)])
        .map_err(|error| format!("Rebuild awake islands: {error}"))?;
    assert!(!manager.islands()[0].sleeping);
    manager
        .update(&mut particles, 0.01)
        .map_err(|error| format!("Wake island: {error}"))?;
    for index in [a, b, c] {
        assert!(
            !particles
                .get(index)
                .ok_or_else(|| format!("Missing island particle {index}"))?
                .sleeping
        );
    }
    assert!(close(manager.islands()[0].sleep_time, 0., 1e-12));
    assert!(manager.rebuild(&particles, &[(a, 99)]).is_err());
    assert!(FPBDIslandManager::new(-1., 0.1, 0.5).is_err());
    assert!(FPBDIslandManager::new(0.1, 0.1, f64::NAN).is_err());
    assert!(manager.set_parameters(0.2, 0.2, 0.1).is_ok());
    assert!(manager.set_parameters(f64::NAN, 0.2, 0.1).is_err());
    Ok(())
}

/// Verify evolution integration, contact solving, sleep and waking.
fn evolution_steps() -> Result<(), String> {
    let identity = FQuat([0., 0., 0., 1.]);
    let floor_shape = FCollisionShape::box_shape([10., 10., 0.5])
        .map_err(|error| format!("Build floor shape: {error}"))?;
    let box_shape = FCollisionShape::box_shape([0.5, 0.5, 0.5])
        .map_err(|error| format!("Build box shape: {error}"))?;
    let mut evolution = FPBDRigidsEvolution::new([0., 0., -10.], 0.4, 0.)
        .map_err(|error| format!("Build evolution: {error}"))?;
    evolution
        .sleep_manager_mut()
        .set_parameters(0.05, 0.05, 0.1)
        .map_err(|error| format!("Set sleep parameters: {error}"))?;
    let floor = evolution
        .add_static(floor_shape, [0., 0., -0.5], identity)
        .map_err(|error| format!("Add floor: {error}"))?;
    let box_index = evolution
        .add_dynamic(box_shape, 1., [0., 0., 1.], identity)
        .map_err(|error| format!("Add box: {error}"))?;
    let dt = 1. / 60.;
    for _ in 0..120 {
        evolution
            .step(dt)
            .map_err(|error| format!("Evolution step: {error}"))?;
    }
    let resting = evolution
        .particles()
        .get(box_index)
        .ok_or("Missing resting box")?;
    assert!(resting.sleeping);
    assert!(close(resting.position[2], 0.5, 0.02));
    assert!(resting.linear_velocity[2].abs() < 0.05);
    let floor_particle = evolution
        .particles()
        .get(floor)
        .ok_or("Missing static floor")?;
    assert_eq!(floor_particle.position, [0., 0., -0.5]);
    assert_eq!(floor_particle.bounds.min[2], -1.);
    assert_eq!(floor_particle.bounds.max[2], 0.);
    let before = resting.position[2];

    if let Some(particle) = evolution.particles_mut().get_mut(box_index) {
        let point = particle.position;
        particle
            .apply_impulse_at([0., 0., 3.], point)
            .map_err(|error| format!("Wake resting box: {error}"))?;
        assert!(!particle.sleeping);
    }
    for _ in 0..5 {
        evolution
            .step(dt)
            .map_err(|error| format!("Woken evolution step: {error}"))?;
    }
    let lifted = evolution
        .particles()
        .get(box_index)
        .ok_or("Missing lifted box")?;
    assert!(lifted.position[2] > before);
    assert!(!lifted.sleeping);

    let mut free = FPBDRigidsEvolution::new([0., 0., -10.], 0., 0.)
        .map_err(|error| format!("Build free evolution: {error}"))?;
    free.sleep_manager_mut()
        .set_parameters(0.05, 0.05, 0.1)
        .map_err(|error| format!("Set free sleep parameters: {error}"))?;
    let sphere =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build sphere shape: {error}"))?;
    let falling_index = free
        .add_dynamic(sphere, 2., [0., 0., 10.], identity)
        .map_err(|error| format!("Add falling sphere: {error}"))?;
    free.step(0.1)
        .map_err(|error| format!("Free fall step: {error}"))?;
    let falling = free
        .particles()
        .get(falling_index)
        .ok_or("Missing falling sphere")?;
    assert!(close(falling.linear_velocity[2], -1., 1e-12));
    assert!(close(falling.position[2], 9.9, 1e-12));
    assert!(!falling.sleeping);

    let mut pair = FPBDRigidsEvolution::new([0., 0., 0.], 0., 0.)
        .map_err(|error| format!("Build pair evolution: {error}"))?;
    pair.sleep_manager_mut()
        .set_parameters(0.05, 0.05, 1.)
        .map_err(|error| format!("Set pair sleep parameters: {error}"))?;
    let sphere =
        FCollisionShape::sphere(1.).map_err(|error| format!("Build pair sphere: {error}"))?;
    let left = pair
        .add_dynamic(sphere.clone(), 1., [0., 0., 0.], identity)
        .map_err(|error| format!("Add left sphere: {error}"))?;
    let right = pair
        .add_dynamic(sphere, 1., [1.5, 0., 0.], identity)
        .map_err(|error| format!("Add right sphere: {error}"))?;
    if let Some(particle) = pair.particles_mut().get_mut(left) {
        particle.linear_velocity = [1., 0., 0.];
    }
    if let Some(particle) = pair.particles_mut().get_mut(right) {
        particle.linear_velocity = [-1., 0., 0.];
    }
    pair.step(0.01)
        .map_err(|error| format!("Sphere pair step: {error}"))?;
    let left_particle = pair.particles().get(left).ok_or("Missing left sphere")?;
    let right_particle = pair.particles().get(right).ok_or("Missing right sphere")?;
    assert!(left_particle.linear_velocity[0].abs() < 1e-9);
    assert!(right_particle.linear_velocity[0].abs() < 1e-9);
    let separation = right_particle.position[0] - left_particle.position[0];
    assert!(close(separation, 1.9, 1e-6));
    assert!(left_particle.position[0] < 0.);

    assert!(FPBDRigidsEvolution::new([0.; 3], -1., 0.).is_err());
    assert!(FPBDRigidsEvolution::new([0.; 3], 0., 1.5).is_err());
    assert!(FPBDRigidsEvolution::new([f64::NAN, 0., 0.], 0., 0.).is_err());
    let mut invalid = FPBDRigidsEvolution::new([0.; 3], 0., 0.)
        .map_err(|error| format!("Build invalid evolution: {error}"))?;
    assert!(invalid.step(0.).is_err());
    assert!(invalid.step(-1.).is_err());
    assert!(invalid.set_solver_iterations(0).is_err());
    assert!(invalid.set_position_correction(-0.1).is_err());
    assert!(invalid.set_position_correction(1.5).is_err());
    assert!(invalid.set_gravity([0., 0., f64::INFINITY]).is_err());
    assert!(close(invalid.gravity()[0], 0., 1e-12));
    assert!(invalid.set_gravity([0., 0., -1.]).is_ok());
    assert!(close(invalid.gravity()[2], -1., 1e-12));
    Ok(())
}

/// Run all Chaos dynamics unit checks.
pub fn run() -> Result<(), String> {
    box_box_manifolds().map_err(|error| format!("Box box manifolds: {error}"))?;
    primitive_manifolds().map_err(|error| format!("Primitive manifolds: {error}"))?;
    convex_manifolds().map_err(|error| format!("Convex manifolds: {error}"))?;
    shape_validation().map_err(|error| format!("Shape validation: {error}"))?;
    particle_integration().map_err(|error| format!("Particle integration: {error}"))?;
    sleep_island_management().map_err(|error| format!("Sleep islands: {error}"))?;
    evolution_steps().map_err(|error| format!("Evolution steps: {error}"))?;
    Ok(())
}
