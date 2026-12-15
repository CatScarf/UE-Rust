use chaos::one_shot_manifolds::collide;
use chaos::{FCollisionShape, FConvexHull, FManifold};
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
) -> Result<FManifold, String> {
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
    let other = chaos::one_shot_manifolds::collide(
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
        FConvexHull::from_box([1., 1., 1.]).map_err(|error| format!("Build cube hull: {error}"))?;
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
    let cloud_hull = FConvexHull::from_point_cloud(&cloud)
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
    assert!(FConvexHull::from_box([1., -1., 1.]).is_err());
    assert!(FConvexHull::from_faces(vec![[0.; 3]; 4], vec![]).is_err());
    Ok(())
}

/// Run all Chaos dynamics unit checks.
pub fn run() -> Result<(), String> {
    box_box_manifolds().map_err(|error| format!("Box box manifolds: {error}"))?;
    primitive_manifolds().map_err(|error| format!("Primitive manifolds: {error}"))?;
    convex_manifolds().map_err(|error| format!("Convex manifolds: {error}"))?;
    shape_validation().map_err(|error| format!("Shape validation: {error}"))?;
    Ok(())
}
