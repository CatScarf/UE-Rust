use chaos::FCapsule;
use chaos::FCollisionShape;
use chaos::FContactPointManifold;
use chaos::FImplicitBox3;
use chaos::basic_broad_phase::FBasicBroadPhase;
use chaos::capsule_convex_contact_point::capsule_convex_contact_point;
use chaos::capsule_triangle_contact_point::construct_capsule_triangle_one_shot_manifold2;
use chaos::collision_constraint_flags::{ECollisionConstraintFlags, FIgnoreCollisionManager};
use chaos::collision_context::{FCollisionContext, FCollisionDetectorSettings};
use chaos::collision_filter::{FParticleCollisionFilter, particle_pair_broad_phase_filter};
use chaos::collision_keys::{FCollisionParticlePairKey, FCollisionShapePairKey};
use chaos::collision_pruning::{
    FParticleEdgeCollisionPruner, FParticleMeshCollisionPruner, FParticleSubSurfaceCollisionPruner,
};
use chaos::collision_visitor::{ECollisionVisitorFlags, ECollisionVisitorResult};
use chaos::contact_point::{EContactPointType, TContactPoint};
use chaos::contact_points_misc_shapes::{
    compute_swept_contact_toi_and_phi_at_target_penetration,
    compute_swept_contact_toi_and_phi_at_target_penetration_from_vectors,
    legacy_compute_swept_contact_toi_and_phi_at_target_penetration, sphere_box_contact_point,
    sphere_sphere_contact_point,
};
use chaos::convex_contact_point::TConvexContactPoint;
use chaos::convex_contact_point_utilities::{
    project_capsule_onto_axis, project_triangle_onto_axis,
};
use chaos::convex_feature::{EConvexFeatureType, FConvexFeature};
use chaos::convex_triangle_contact_point::construct_convex_triangle_one_shot_manifold2;
use chaos::epa::{EEPAResult, epa};
use chaos::external_collision_data::{FBreakingData, FCollidingData};
use chaos::geometry_queries::make_pose;
use chaos::gjk_contact_point_swept::generic_convex_convex_contact_point_swept;
use chaos::gjk_raycast::gjk_raycast;
use chaos::gjk_shape::{TGJKShape, TGJKShapeTransformed};
use chaos::gjk_simplex_data::TGJKSimplexData;
use chaos::particle_handle::FPBDRigidParticles;
use chaos::pbd_collision_constraints_util::compute_hash_table;
use chaos::sim_raycast::{FSimRaycastHit, FSimRaycastRay, sim_raycast_implicit};
use chaos::sim_sweep::FSimSweepParticleHit;
use chaos::sphere::TSphere;
use chaos::sphere_convex_contact_point::sphere_convex_contact_point;
use chaos::sphere_triangle_contact_point::construct_sphere_triangle_one_shot_manifold;
use chaos::stats_data::{FStatData, FStatHelper};
use ue_core::transform::FQuat;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Build the identity quaternion.
fn identity() -> FQuat {
    FQuat([0., 0., 0., 1.])
}

/// Verify EPA penetration, direction, witnesses and failure results.
fn epa_overlap() -> Result<(), String> {
    let first = FImplicitBox3::axis_aligned([0.; 3], [1.; 3])
        .map_err(|error| format!("Build first box: {error}"))?;
    let second = FImplicitBox3::axis_aligned([0.5, 0., 0.], [1.; 3])
        .map_err(|error| format!("Build second box: {error}"))?;
    let result = epa(&first, &second, 1e-3);
    assert!(matches!(
        result.result,
        EEPAResult::Ok | EEPAResult::MaxIterations
    ));
    assert!(result.penetration > 0.);
    assert!(result.direction[0] > 0.9);
    assert!(result.witness_a.iter().all(|value| value.is_finite()));
    assert!(result.witness_b.iter().all(|value| value.is_finite()));
    assert!(result.penetration <= 1.6);
    let separated = FImplicitBox3::axis_aligned([3., 0., 0.], [1.; 3])
        .map_err(|error| format!("Build separated box: {error}"))?;
    let result = epa(&first, &separated, 1e-3);
    assert_eq!(result.result, EEPAResult::BadInitialSimplex);
    assert!(close(result.penetration, 0., 1e-12));
    let invalid = epa(&first, &second, 0.);
    assert_eq!(invalid.result, EEPAResult::Degenerate);
    let unnormalized = FImplicitBox3::axis_aligned([0.; 3], [2.; 3])
        .map_err(|error| format!("Build larger box: {error}"))?;
    assert_eq!(epa(&first, &unnormalized, 1e-3).result, EEPAResult::Ok);
    Ok(())
}

/// Verify swept-contact TOI and phi helpers.
fn swept_contact_helpers() -> Result<(), String> {
    let mut toi = 0.;
    let mut phi = 0.;
    let hit = compute_swept_contact_toi_and_phi_at_target_penetration(
        -1., 10., 4., 0., 0.1, &mut toi, &mut phi,
    );
    assert!(hit);
    assert!(close(toi, 0.41, 1e-9));
    assert!(close(phi, -0.1, 1e-9));

    let (vector_hit, vector_toi, vector_phi) =
        compute_swept_contact_toi_and_phi_at_target_penetration_from_vectors(
            [0., 0., 1.],
            [0., 0., -1.],
            10.,
            4.,
            0.,
            0.1,
        );
    assert!(vector_hit);
    assert!(close(vector_toi, toi, 1e-9));
    assert!(close(vector_phi, phi, 1e-9));

    let mut legacy_toi = 0.4;
    let mut legacy_phi = 0.;
    legacy_compute_swept_contact_toi_and_phi_at_target_penetration(
        -1.,
        10.,
        0.,
        0.1,
        &mut legacy_toi,
        &mut legacy_phi,
    );
    assert!(close(legacy_toi, 0.41, 1e-9));
    assert!(close(legacy_phi, -0.1, 1e-9));
    let mut ignored_toi = 2.;
    let mut ignored_phi = 0.5;
    legacy_compute_swept_contact_toi_and_phi_at_target_penetration(
        -1.,
        10.,
        0.,
        0.1,
        &mut ignored_toi,
        &mut ignored_phi,
    );
    assert!(close(ignored_toi, 2., 1e-12));
    assert!(close(ignored_phi, 0.5, 1e-12));

    let mut miss_toi = 0.;
    let mut miss_phi = 0.;
    assert!(!compute_swept_contact_toi_and_phi_at_target_penetration(
        1.,
        10.,
        4.,
        0.,
        0.1,
        &mut miss_toi,
        &mut miss_phi,
    ));
    Ok(())
}

/// Verify spatial hashing and swept GJK contact point generation.
fn constraint_utils_and_swept_contact() -> Result<(), String> {
    let bounds = chaos::FAABB3::new([0.; 3], [10.; 3]);
    let points = vec![[0.1, 0., 0.], [0.2, 0., 0.], [5., 0., 0.]];
    let table = compute_hash_table(&points, &bounds, 1.)
        .map_err(|error| format!("Point hash table: {error}"))?;
    assert_eq!(
        table.values().map(|entries| entries.len()).sum::<usize>(),
        3
    );
    assert!(table.values().any(|entries| entries.len() == 2));
    assert!(compute_hash_table(&points, &bounds, 0.).is_err());
    assert!(compute_hash_table(&points, &bounds, f64::NAN).is_err());

    let collision = FCollidingData {
        location: [1., 1., 1.],
        ..Default::default()
    };
    let collision_table = compute_hash_table(&[collision], &bounds, 1.)
        .map_err(|error| format!("Collision hash table: {error}"))?;
    assert_eq!(
        collision_table
            .values()
            .map(|entries| entries.len())
            .sum::<usize>(),
        1
    );
    let breaking = FBreakingData {
        location: [2., 2., 2.],
        ..Default::default()
    };
    let breaking_table = compute_hash_table(&[breaking], &bounds, 1.)
        .map_err(|error| format!("Breaking hash table: {error}"))?;
    assert_eq!(
        breaking_table
            .values()
            .map(|entries| entries.len())
            .sum::<usize>(),
        1
    );

    let sphere =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build swept sphere: {error}"))?;
    let box_shape = FCollisionShape::box_shape([1., 1., 1.])
        .map_err(|error| format!("Build swept box: {error}"))?;
    let start = make_pose([-3., 0., 0.]);
    let target = make_pose([0., 0., 0.]);
    let (contact, time) = generic_convex_convex_contact_point_swept(
        &sphere,
        &start,
        &box_shape,
        &target,
        [1., 0., 0.],
        10.,
        0.01,
    )
    .map_err(|error| format!("Swept contact: {error}"))?
    .ok_or("Swept contact missed the box")?;
    assert!(time > 0. && time < 0.2);
    assert!(close(contact.separation, -0.01, 1e-12));
    assert!(contact.location.iter().all(|value| value.is_finite()));
    let miss = generic_convex_convex_contact_point_swept(
        &sphere,
        &make_pose([-3., 0., 10.]),
        &box_shape,
        &target,
        [1., 0., 0.],
        10.,
        0.,
    )
    .map_err(|error| format!("Swept contact miss: {error}"))?;
    assert!(miss.is_none());
    assert!(
        generic_convex_convex_contact_point_swept(
            &sphere,
            &start,
            &box_shape,
            &target,
            [1., 0., 0.],
            10.,
            -1.,
        )
        .is_err()
    );
    Ok(())
}

/// Verify GJK warm-start data, shape wrappers, raycasts, flags and stats.
fn gjk_data_shapes_flags_stats() -> Result<(), String> {
    let mut simplex = TGJKSimplexData::new();
    assert_eq!(simplex.num_verts, 0);
    simplex.as_[0] = [2., 0., 0.];
    simplex
        .save(1)
        .map_err(|error| format!("Save simplex: {error}"))?;
    let (num_verts, normal, distance) = simplex
        .restore(&make_pose([0.; 3]), 1e-6)
        .ok_or("Simple GJK restore failed")?;
    assert_eq!(num_verts, 1);
    assert!(close(normal[0], 1., 1e-12));
    assert!(close(distance, 2., 1e-12));
    simplex.as_[0] = [2., 1., 0.];
    simplex.as_[1] = [-2., 1., 0.];
    simplex
        .save(2)
        .map_err(|error| format!("Save segment: {error}"))?;
    let (num_verts, normal, distance) = simplex
        .restore(&make_pose([0.; 3]), 1e-6)
        .ok_or("Segment GJK restore failed")?;
    assert_eq!(num_verts, 2);
    assert!(close(normal[1], 1., 1e-12));
    assert!(close(distance, 1., 1e-12));
    simplex.reset();
    assert!(simplex.restore(&make_pose([0.; 3]), 1e-6).is_none());
    assert!(simplex.save(5).is_err());

    let box_shape = FImplicitBox3::axis_aligned([0.; 3], [1.; 3])
        .map_err(|error| format!("Build GJK box: {error}"))?;
    let gjk_shape =
        TGJKShape::new(box_shape, 0.1).map_err(|error| format!("Build GJK shape: {error}"))?;
    assert!(close(gjk_shape.get_margin(), 0.1, 1e-12));
    assert!(gjk_shape.is_convex());
    let support = gjk_shape.support_core([1., 0., 0.], 0.);
    assert!(close(support[0], 1.1, 1e-12));
    let transformed = TGJKShapeTransformed::new(gjk_shape, make_pose([2., 0., 0.]));
    let support = transformed.support_core([1., 0., 0.], 0.);
    assert!(close(support[0], 3.1, 1e-12));
    assert!(close(transformed.get_transform().translation[0], 2., 1e-12));

    let sphere =
        FCollisionShape::sphere(0.5).map_err(|error| format!("Build raycast sphere: {error}"))?;
    let query_box = FCollisionShape::box_shape([1., 1., 1.])
        .map_err(|error| format!("Build raycast box: {error}"))?;
    let hit = gjk_raycast(
        &sphere,
        &make_pose([-3., 0., 0.]),
        &query_box,
        &make_pose([0.; 3]),
        [1., 0., 0.],
        10.,
        0.,
    )
    .map_err(|error| format!("GJK raycast: {error}"))?
    .ok_or("GJK raycast missed the box")?;
    assert!(hit.0 > 0. && hit.0 < 0.2);
    assert!(
        gjk_raycast(
            &sphere,
            &make_pose([-3., 0., 10.]),
            &query_box,
            &make_pose([0.; 3]),
            [1., 0., 0.],
            10.,
            0.,
        )
        .map_err(|error| format!("GJK raycast miss: {error}"))?
        .is_none()
    );
    assert!(
        gjk_raycast(
            &sphere,
            &make_pose([-3., 0., 0.]),
            &query_box,
            &make_pose([0.; 3]),
            [1., 0., 0.],
            0.,
            0.,
        )
        .is_err()
    );

    assert_eq!(ECollisionConstraintFlags::None.bits(), 0);
    assert_eq!(ECollisionConstraintFlags::SmoothEdgeCollisions.bits(), 2);
    let mut ignore = FIgnoreCollisionManager::new();
    ignore.add_ignore_collisions_for(2, 1);
    assert!(ignore.is_ignored(1, 2));
    assert_eq!(ignore.num_ignored_pairs(), 1);
    assert_eq!(ignore.remove_ignore_collisions_for(1, 2), 1);
    assert_eq!(ignore.remove_ignore_collisions_for(1, 2), 0);
    ignore.push_producer_storage_data_external(7);
    assert_eq!(ignore.get_external_timestamp(), 7);
    ignore.reset();
    assert_eq!(ignore.num_ignored_pairs(), 0);

    let mut helper = FStatHelper::default();
    helper.record(3);
    helper.record(20);
    assert_eq!(helper.total(), 2);
    let mut stats = FStatData::new(true);
    assert!(stats.is_enabled());
    stats.increment_simulated_particles();
    stats.record_bounds_data(chaos::FAABB3::new([0.; 3], [1.; 3]));
    stats.record_broadphase_potentials(4);
    stats.increment_count_np(2);
    stats.increment_rejected_np();
    stats.finalize_data();
    let imp = stats.get_stat_imp().ok_or("Missing enabled statistics")?;
    assert_eq!(imp.simulated_particles, 1);
    assert_eq!(imp.num_potentials, 4);
    assert_eq!(imp.count_np, 2);
    assert_eq!(imp.rejected_np, 1);
    assert_eq!(imp.bounds_distribution.total(), 1);
    assert_eq!(imp.broadphase_potentials.total(), 1);
    let mut disabled = FStatData::new(false);
    assert!(!disabled.is_enabled());
    disabled.increment_simulated_particles();
    disabled.increment_rejected_np();
    assert!(disabled.get_stat_imp().is_none());
    Ok(())
}

/// Verify contact point data and shape-specific contact point helpers.
fn contact_point_shapes() -> Result<(), String> {
    let default_contact = TContactPoint::default();
    assert!(!default_contact.is_set());
    assert_eq!(default_contact.phi, f64::MAX);
    assert_eq!(default_contact.face_index, -1);
    assert_eq!(default_contact.contact_type, EContactPointType::Unknown);
    assert_eq!(default_contact.local_triangle_edge_index, -1);
    let positive_contact = TContactPoint {
        phi: -0.1,
        contact_type: EContactPointType::VertexPlane,
        ..Default::default()
    };
    assert!(positive_contact.is_set());

    let box_shape = FImplicitBox3::axis_aligned([0.; 3], [1.; 3])
        .map_err(|error| format!("Build contact box: {error}"))?;
    let box_pose = make_pose([0.; 3]);
    let sphere =
        TSphere::new([0.; 3], 0.5).map_err(|error| format!("Build contact sphere: {error}"))?;
    let sphere_pose = make_pose([1.3, 0., 0.]);
    let contact = sphere_convex_contact_point(&sphere, &sphere_pose, &box_shape, &box_pose);
    assert!(contact.is_set());
    assert!(contact.phi < 0.);
    assert!(
        contact
            .shape_contact_points
            .iter()
            .all(|point| point.iter().all(|value| value.is_finite()))
    );
    let miss =
        sphere_convex_contact_point(&sphere, &make_pose([4., 0., 0.]), &box_shape, &box_pose);
    assert!(!miss.is_set());

    let capsule =
        FCapsule::new(0.5, 1.).map_err(|error| format!("Build contact capsule: {error}"))?;
    let capsule_contact =
        capsule_convex_contact_point(&capsule, &make_pose([1.2, 0., 0.]), &box_shape, &box_pose);
    assert!(capsule_contact.is_set());
    assert!(capsule_contact.phi < 0.);
    let capsule_miss =
        capsule_convex_contact_point(&capsule, &make_pose([3., 0., 0.]), &box_shape, &box_pose);
    assert!(!capsule_miss.is_set());
    Ok(())
}

/// Verify convex features, sphere triangle and misc shape contact points.
fn convex_contacts_and_triangles() -> Result<(), String> {
    let feature = FConvexFeature::default();
    assert_eq!(feature.object_index, -1);
    assert_eq!(feature.feature_type, EConvexFeatureType::Unknown);
    let mut convex = TConvexContactPoint::default();
    assert!(!convex.is_set());
    assert_eq!(convex.get_contact_point_type(), EContactPointType::Unknown);
    convex.phi = -0.1;
    convex.features[0].feature_type = EConvexFeatureType::Vertex;
    convex.features[1].feature_type = EConvexFeatureType::Plane;
    assert!(convex.is_set());
    assert_eq!(
        convex.get_contact_point_type(),
        EContactPointType::VertexPlane
    );
    convex.features[0].feature_type = EConvexFeatureType::Plane;
    convex.features[1].feature_type = EConvexFeatureType::Vertex;
    assert_eq!(
        convex.get_contact_point_type(),
        EContactPointType::PlaneVertex
    );
    convex.features[0].feature_type = EConvexFeatureType::Vertex;
    assert_eq!(convex.get_contact_point_type(), EContactPointType::EdgeEdge);
    convex.features[0].feature_type = EConvexFeatureType::Unknown;
    assert_eq!(convex.get_contact_point_type(), EContactPointType::Unknown);

    let sphere =
        TSphere::new([0.; 3], 0.5).map_err(|error| format!("Build triangle sphere: {error}"))?;
    let triangle = [[-1., -1., -0.3], [1., -1., -0.3], [0., 1., -0.3]];
    let mut manifold = FContactPointManifold {
        normal: [0.; 3],
        points: Vec::new(),
    };
    construct_sphere_triangle_one_shot_manifold(&sphere, &triangle, 0., &mut manifold);
    assert_eq!(manifold.points.len(), 1);
    assert!(close(manifold.points[0].separation, -0.2, 1e-9));
    assert!(close(manifold.points[0].location[2], -0.3, 1e-9));
    assert!(manifold.normal[2] > 0.9);
    construct_sphere_triangle_one_shot_manifold(&sphere, &triangle, -0.5, &mut manifold);
    assert!(manifold.points.is_empty());

    let first_sphere = TSphere::new([0.; 3], 0.5)
        .map_err(|error| format!("Build first contact sphere: {error}"))?;
    let second_sphere = TSphere::new([0.; 3], 0.5)
        .map_err(|error| format!("Build second contact sphere: {error}"))?;
    let identity_pose = make_pose([0.; 3]);
    let contact = sphere_sphere_contact_point(
        &first_sphere,
        &identity_pose,
        &second_sphere,
        &make_pose([0.8, 0., 0.]),
        0.,
    );
    assert!(contact.is_set());
    assert!(close(contact.phi, -0.2, 1e-9));
    assert_eq!(contact.contact_type, EContactPointType::VertexVertex);
    let miss = sphere_sphere_contact_point(
        &first_sphere,
        &identity_pose,
        &second_sphere,
        &make_pose([2., 0., 0.]),
        0.,
    );
    assert!(!miss.is_set());

    let box_shape = FImplicitBox3::axis_aligned([0.; 3], [1.; 3])
        .map_err(|error| format!("Build sphere box: {error}"))?;
    let box_contact = sphere_box_contact_point(
        &first_sphere,
        &make_pose([1.3, 0., 0.]),
        &box_shape,
        &identity_pose,
        0.,
    );
    assert!(box_contact.is_set());
    assert!(box_contact.phi < 0.);
    let box_miss = sphere_box_contact_point(
        &first_sphere,
        &make_pose([3., 0., 0.]),
        &box_shape,
        &identity_pose,
        0.,
    );
    assert!(!box_miss.is_set());
    Ok(())
}

/// Verify capsule/convex triangle manifolds and axis projection helpers.
fn triangle_manifolds_and_projection() -> Result<(), String> {
    let triangle = [[-2., -2., -0.6], [2., -2., -0.6], [0., 2., -0.6]];
    let capsule =
        FCapsule::new(0.5, 1.).map_err(|error| format!("Build triangle capsule: {error}"))?;
    let mut manifold = FContactPointManifold {
        normal: [0.; 3],
        points: Vec::new(),
    };
    construct_capsule_triangle_one_shot_manifold2(&capsule, &triangle, 0., &mut manifold);
    assert_eq!(manifold.points.len(), 1);
    assert!(
        close(manifold.points[0].separation, -0.4, 1e-9),
        "capsule separation {}",
        manifold.points[0].separation
    );
    construct_capsule_triangle_one_shot_manifold2(&capsule, &triangle, -0.5, &mut manifold);
    assert!(manifold.points.is_empty());

    let box_shape = FImplicitBox3::axis_aligned([0.; 3], [0.5; 3])
        .map_err(|error| format!("Build triangle box: {error}"))?;
    let flat_triangle = [[-2., -2., 0.], [2., -2., 0.], [0., 2., 0.]];
    construct_convex_triangle_one_shot_manifold2(&box_shape, &flat_triangle, 0., &mut manifold);
    assert_eq!(manifold.points.len(), 1);
    assert!(close(manifold.points[0].separation, -0.5, 1e-9));
    assert!(manifold.normal[2] > 0.9);
    construct_convex_triangle_one_shot_manifold2(&box_shape, &flat_triangle, -0.6, &mut manifold);
    assert!(manifold.points.is_empty());

    let (minimum, maximum, min_index, max_index) =
        project_triangle_onto_axis(&flat_triangle, [1., 0., 0.], [0.; 3]);
    assert!(close(minimum, -2., 1e-12));
    assert!(close(maximum, 2., 1e-12));
    assert_eq!((min_index, max_index), (0, 1));
    let (minimum, maximum, min_index, max_index) =
        project_capsule_onto_axis(&capsule, [0., 0., 1.], [0.; 3]);
    assert!(close(minimum, -0.5, 1e-12));
    assert!(close(maximum, 0.5, 1e-12));
    assert_eq!((min_index, max_index), (0, 1));
    Ok(())
}

/// Verify collision keys and the basic broad phase overlap producer.
fn collision_keys_and_broad_phase() -> Result<(), String> {
    let empty = FCollisionParticlePairKey::default();
    assert_eq!(empty.get_key(), 0);
    let symmetric = FCollisionParticlePairKey::new(1, 2, true);
    let reversed = FCollisionParticlePairKey::new(2, 1, true);
    assert_eq!(symmetric, reversed);
    assert_eq!(symmetric.get_key(), reversed.get_key());
    let asymmetric = FCollisionParticlePairKey::new(2, 1, false);
    assert_ne!(asymmetric, reversed);
    let local = FCollisionParticlePairKey::new_with_local_ids(1, true, 2, false, true);
    assert_ne!(local.get_key(), symmetric.get_key());
    assert_eq!(local.get_hash(), local.get_hash());
    let shape01 = FCollisionShapePairKey::new(0, 1);
    let shape10 = FCollisionShapePairKey::new(1, 0);
    assert_ne!(shape01, shape10);
    assert_eq!(
        shape01.get_key(),
        FCollisionShapePairKey::new(0, 1).get_key()
    );

    let shape = FCollisionShape::sphere(0.5)
        .map_err(|error| format!("Build broad phase sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add broad phase particle: {error}"))?;
    particles
        .add_dynamic(shape.clone(), 1., [0.5, 0., 0.], identity())
        .map_err(|error| format!("Add broad phase particle: {error}"))?;
    particles
        .add_dynamic(shape, 1., [3., 0., 0.], identity())
        .map_err(|error| format!("Add broad phase particle: {error}"))?;
    let broad_phase = FBasicBroadPhase::new(vec![[0, 1], [0, 2]], vec![0], vec![1, 2]);
    let mut overlaps = Vec::new();
    broad_phase
        .produce_overlaps(&particles, &mut overlaps)
        .map_err(|error| format!("Produce overlaps: {error}"))?;
    assert_eq!(overlaps.len(), 2);
    assert!(overlaps.iter().all(|pair| *pair == [0, 1]));
    let invalid = FBasicBroadPhase::new(vec![[0, 9]], vec![], vec![]);
    assert!(invalid.produce_overlaps(&particles, &mut overlaps).is_err());
    Ok(())
}

/// Verify simulation raycasts against implicit boxes.
fn simulation_raycast() -> Result<(), String> {
    let mut default_hit = FSimSweepParticleHit::default();
    assert!(!default_hit.is_hit());
    default_hit.hit_particle = Some(3);
    assert!(default_hit.is_hit());
    default_hit.init();
    assert!(!default_hit.is_hit());

    let box_shape = FImplicitBox3::axis_aligned([0.; 3], [1.; 3])
        .map_err(|error| format!("Build raycast box: {error}"))?;
    let box_pose = make_pose([0.; 3]);
    let ray = FSimRaycastRay {
        start_pos: [-3., 0., 0.],
        dir: [1., 0., 0.],
        length: 10.,
    };
    let mut hit = FSimRaycastHit::default();
    let did_hit = sim_raycast_implicit(&ray, &box_shape, &box_pose, &mut hit)
        .map_err(|error| format!("Simulation raycast: {error}"))?;
    assert!(did_hit);
    assert!(hit.is_hit());
    assert!(close(hit.hit_distance, 2., 1e-12));
    assert!(close(hit.hit_toi, 0.2, 1e-12));
    assert!(close(hit.hit_position[0], -1., 1e-12));
    assert!(close(hit.hit_normal[0], -1., 1e-12));
    assert_eq!(hit.hit_face_index, -1);

    hit.hit_distance = 0.5;
    hit.hit_position = [9., 9., 9.];
    sim_raycast_implicit(&ray, &box_shape, &box_pose, &mut hit)
        .map_err(|error| format!("Closer simulation raycast: {error}"))?;
    assert!(close(hit.hit_distance, 0.5, 1e-12));
    assert_eq!(hit.hit_position, [9., 9., 9.]);
    hit.hit_distance = 5.;
    sim_raycast_implicit(&ray, &box_shape, &box_pose, &mut hit)
        .map_err(|error| format!("Nearer simulation raycast: {error}"))?;
    assert!(close(hit.hit_distance, 2., 1e-12));

    let miss_ray = FSimRaycastRay {
        start_pos: [-3., 0., 10.],
        dir: [1., 0., 0.],
        length: 10.,
    };
    let mut miss = FSimRaycastHit::default();
    let did_miss = sim_raycast_implicit(&miss_ray, &box_shape, &box_pose, &mut miss)
        .map_err(|error| format!("Simulation raycast miss: {error}"))?;
    assert!(!did_miss);
    assert!(!miss.is_hit());
    let invalid = FSimRaycastRay {
        start_pos: [0.; 3],
        dir: [0.; 3],
        length: 10.,
    };
    assert!(sim_raycast_implicit(&invalid, &box_shape, &box_pose, &mut miss).is_err());
    Ok(())
}

/// Verify broad phase collision filtering and contact pruning policies.
fn collision_filter_and_pruning() -> Result<(), String> {
    let first = FParticleCollisionFilter {
        particle_id: 1,
        ..Default::default()
    };
    let second = FParticleCollisionFilter {
        particle_id: 2,
        ..Default::default()
    };
    assert!(particle_pair_broad_phase_filter(&first, &second, None));
    assert!(!particle_pair_broad_phase_filter(&first, &first, None));
    let disabled = FParticleCollisionFilter {
        particle_id: 2,
        disabled: true,
        ..Default::default()
    };
    assert!(!particle_pair_broad_phase_filter(&first, &disabled, None));
    let kinematic_a = FParticleCollisionFilter {
        particle_id: 1,
        is_kinematic: true,
        ..Default::default()
    };
    let kinematic_b = FParticleCollisionFilter {
        particle_id: 2,
        is_kinematic: true,
        ..Default::default()
    };
    assert!(!particle_pair_broad_phase_filter(
        &kinematic_a,
        &kinematic_b,
        None
    ));
    let grouped = FParticleCollisionFilter {
        particle_id: 2,
        collision_group: 3,
        ..Default::default()
    };
    let other_group = FParticleCollisionFilter {
        particle_id: 3,
        collision_group: 4,
        ..Default::default()
    };
    assert!(!particle_pair_broad_phase_filter(
        &grouped,
        &other_group,
        None
    ));
    let disabled_group = FParticleCollisionFilter {
        particle_id: 2,
        collision_group: -1,
        ..Default::default()
    };
    assert!(!particle_pair_broad_phase_filter(
        &first,
        &disabled_group,
        None
    ));
    let mut ignore = FIgnoreCollisionManager::new();
    ignore.add_ignore_collisions_for(1, 2);
    assert!(!particle_pair_broad_phase_filter(
        &first,
        &second,
        Some(&ignore)
    ));
    let no_ignore = FParticleCollisionFilter {
        particle_id: 2,
        use_ignore_collision_manager: false,
        ..Default::default()
    };
    let no_ignore_first = FParticleCollisionFilter {
        particle_id: 1,
        use_ignore_collision_manager: false,
        ..Default::default()
    };
    assert!(particle_pair_broad_phase_filter(
        &no_ignore_first,
        &no_ignore,
        Some(&ignore)
    ));

    let edge = TContactPoint {
        contact_type: EContactPointType::EdgeEdge,
        ..Default::default()
    };
    let face = TContactPoint {
        contact_type: EContactPointType::VertexPlane,
        ..Default::default()
    };
    let mut contacts = vec![edge, face];
    FParticleEdgeCollisionPruner::new(7).prune(&mut contacts);
    assert_eq!(contacts.len(), 1);
    assert_eq!(contacts[0].contact_type, EContactPointType::VertexPlane);

    let mesh_edge = TContactPoint {
        contact_type: EContactPointType::EdgeEdge,
        face_index: 0,
        ..Default::default()
    };
    let mesh_face = TContactPoint {
        contact_type: EContactPointType::PlaneVertex,
        face_index: 0,
        ..Default::default()
    };
    let open_edge = TContactPoint {
        contact_type: EContactPointType::EdgeEdge,
        face_index: -1,
        ..Default::default()
    };
    let mut mesh_contacts = vec![mesh_edge, mesh_face, open_edge];
    FParticleMeshCollisionPruner::new(7).prune(&mut mesh_contacts);
    assert_eq!(mesh_contacts.len(), 2);
    assert!(mesh_contacts.iter().any(|contact| contact.face_index == -1));

    let up_edge = TContactPoint {
        contact_type: EContactPointType::EdgeEdge,
        shape_contact_normal: [0., 0., 1.],
        ..Default::default()
    };
    let side_edge = TContactPoint {
        contact_type: EContactPointType::EdgeEdge,
        shape_contact_normal: [1., 0., 0.],
        ..Default::default()
    };
    let mut sub_contacts = vec![up_edge, side_edge, face];
    FParticleSubSurfaceCollisionPruner::new(7).prune([0., 0., 1.], &mut sub_contacts);
    assert_eq!(sub_contacts.len(), 2);
    Ok(())
}

/// Verify collision detector settings, context state and visitor flags.
fn collision_context_and_visitors() -> Result<(), String> {
    assert_ne!(
        ECollisionVisitorResult::Stop,
        ECollisionVisitorResult::Continue
    );
    let flags = ECollisionVisitorFlags(0);
    assert_eq!(flags.bits(), 0);
    assert!(!flags.contains(ECollisionVisitorFlags::VISIT_SLEEPING));
    assert_eq!(
        ECollisionVisitorFlags::VISIT_DEFAULT,
        ECollisionVisitorFlags::VISIT_SLEEPING
    );
    assert_eq!(ECollisionVisitorFlags::VISIT_ALL_CURRENT, 6);
    assert_eq!(ECollisionVisitorFlags::VISIT_ALL_CURRENT_AND_EXPIRED, 14);
    assert!(
        flags
            .union(ECollisionVisitorFlags(
                ECollisionVisitorFlags::VISIT_DISABLED
            ))
            .contains(ECollisionVisitorFlags::VISIT_DISABLED)
    );

    let settings = FCollisionDetectorSettings::default();
    assert_eq!(settings.bounds_expansion, 0.);
    assert!(settings.filtering_enabled);
    assert!(!settings.defer_narrow_phase);
    assert!(settings.allow_manifolds);
    assert!(settings.allow_manifold_reuse);
    assert!(settings.allow_ccd);
    assert!(!settings.allow_macd);
    assert_eq!(settings.get_name(), "");
    let mut context = FCollisionContext::new();
    assert!(context.get_settings().is_err());
    assert_eq!(context.get_allocator(), None);
    assert_eq!(context.get_mid_phase(), None);
    context.set_settings(settings);
    context.set_allocator(Some(4));
    context.set_mid_phase(Some(9));
    assert_eq!(context.get_settings()?.bounds_expansion, 0.);
    assert_eq!(context.get_allocator(), Some(4));
    assert_eq!(context.get_mid_phase(), Some(9));
    context.reset();
    assert!(context.get_settings().is_err());
    assert_eq!(context.get_allocator(), None);
    assert_eq!(context.get_mid_phase(), None);
    Ok(())
}

/// Run all narrow-phase EPA and swept contact unit checks.
pub fn run() -> Result<(), String> {
    epa_overlap().map_err(|error| format!("EPA overlap: {error}"))?;
    swept_contact_helpers().map_err(|error| format!("Swept contact helpers: {error}"))?;
    constraint_utils_and_swept_contact()
        .map_err(|error| format!("Constraint utils and swept contact: {error}"))?;
    gjk_data_shapes_flags_stats()
        .map_err(|error| format!("GJK data shapes flags stats: {error}"))?;
    contact_point_shapes().map_err(|error| format!("Contact point shapes: {error}"))?;
    convex_contacts_and_triangles()
        .map_err(|error| format!("Convex contacts and triangles: {error}"))?;
    triangle_manifolds_and_projection()
        .map_err(|error| format!("Triangle manifolds and projection: {error}"))?;
    collision_keys_and_broad_phase()
        .map_err(|error| format!("Collision keys and broad phase: {error}"))?;
    simulation_raycast().map_err(|error| format!("Simulation raycast: {error}"))?;
    collision_filter_and_pruning()
        .map_err(|error| format!("Collision filter and pruning: {error}"))?;
    collision_context_and_visitors()
        .map_err(|error| format!("Collision context and visitors: {error}"))?;
    Ok(())
}
