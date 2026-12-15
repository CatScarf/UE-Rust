use chaos::FCollisionShape;
use chaos::cluster_creation_parameters::{EConnectionMethod, FClusterCreationParameters};
use chaos::cluster_union_manager::{
    EClusterUnionOperation, EClusterUnionOperationTiming, FClusterUnionCreationParameters,
    FClusterUnionManager, FClusterUnionParticleProperties,
};
use chaos::particle_handle::FPBDRigidParticles;
use chaos::pbd_clustered_particles::FConnectivityEdge;
use chaos::pbd_rigid_clustering::{FClusterDestoryParameters, FRigidClustering};
use chaos::pbd_rigid_clustering_algo::{
    EInertiaOperations, EMassOffsetType, adjust_cluster_inertia, move_cluster_to_mass_offset,
    update_cluster_mass_properties,
};
use chaos::pbd_rigid_clustering_types::EDamageEvaluationModel;
use ue_core::transform::FQuat;

/// Compare two floating point values with an absolute tolerance.
fn close(left: f64, right: f64, tolerance: f64) -> bool {
    (left - right).abs() <= tolerance
}

/// Build the identity quaternion.
fn identity() -> FQuat {
    FQuat([0., 0., 0., 1.])
}

/// Verify cluster creation types and connectivity edge compatibility.
fn cluster_types() -> Result<(), String> {
    let parameters = FClusterCreationParameters::default();
    assert!(close(parameters.collision_thickness_percent, 0.3, 1e-12));
    assert_eq!(parameters.max_num_connections, 100);
    assert!(parameters.clean_collision_particles);
    assert!(parameters.copy_collision_particles);
    assert!(parameters.generate_connection_graph);
    assert_eq!(
        parameters.connection_method,
        EConnectionMethod::MinimalSpanningSubsetDelaunayTriangulation
    );
    assert!(close(parameters.scale[0], 1., 1e-12));
    assert!(!parameters.is_anchored);
    assert!(parameters.enable_strain_on_collision);
    assert_eq!(EConnectionMethod::None as u8, 5);
    assert_eq!(
        EDamageEvaluationModel::StrainFromMaterialStrengthAndConnectivity as u8,
        1
    );
    let destroy = FClusterDestoryParameters::default();
    assert!(destroy.return_internal_only);
    let mut edge = FConnectivityEdge::new(7, 0.25);
    assert_eq!(edge.sibling, 7);
    assert!(close(edge.strain as f64, 0.25, 1e-6));
    edge.set_area(3.5);
    assert!(close(edge.get_area() as f64, 3.5, 1e-6));
    Ok(())
}

/// Verify connectivity strain propagation, fracture and child release.
fn clustering_fracture() -> Result<(), String> {
    let mut clustering = FRigidClustering::new();
    clustering
        .add_cluster_node(0, 10.)
        .map_err(|error| format!("Add root: {error}"))?;
    clustering
        .add_cluster_node(1, 10.)
        .map_err(|error| format!("Add child: {error}"))?;
    clustering
        .add_cluster_node(2, 10.)
        .map_err(|error| format!("Add child: {error}"))?;
    clustering
        .add_cluster_node(3, 10.)
        .map_err(|error| format!("Add child: {error}"))?;
    clustering
        .add_child(0, 1)
        .map_err(|error| format!("Add child link: {error}"))?;
    clustering
        .add_child(0, 2)
        .map_err(|error| format!("Add child link: {error}"))?;
    clustering
        .add_child(0, 3)
        .map_err(|error| format!("Add child link: {error}"))?;
    clustering
        .create_node_connection(1, 2, 0.8)
        .map_err(|error| format!("Add connection: {error}"))?;
    clustering
        .create_node_connection(2, 3, 0.4)
        .map_err(|error| format!("Add connection: {error}"))?;
    clustering.set_generate_cluster_breaking(true);
    assert!(clustering.get_do_generate_breaking_data());
    clustering
        .set_external_strain(2, 0.6)
        .map_err(|error| format!("Set external strain: {error}"))?;
    let events = clustering
        .run_clustering_step()
        .map_err(|error| format!("Run clustering: {error}"))?;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].particle, 3);
    assert_eq!(events[0].old_parent, Some(0));
    assert!(events[0].new_cluster_id > 0);
    assert!(close(events[0].strain, 0., 1e-12));
    assert_eq!(clustering.get_breaking_events().len(), 1);
    assert_eq!(
        clustering
            .get_parent(3)
            .map_err(|error| format!("Get parent: {error}"))?,
        None
    );
    assert_eq!(
        clustering
            .get_children(0)
            .map_err(|error| format!("Get children: {error}"))?,
        vec![1, 2]
    );
    assert_eq!(
        clustering
            .get_connectivity(2)
            .map_err(|error| format!("Get connectivity: {error}"))?
            .len(),
        1
    );
    assert!(
        clustering
            .get_connectivity(3)
            .map_err(|error| format!("Get connectivity: {error}"))?
            .is_empty()
    );

    clustering
        .set_cluster_connection_factor(0.5)
        .map_err(|error| format!("Set connection factor: {error}"))?;
    clustering
        .set_external_strain(0, 0.8)
        .map_err(|error| format!("Set root strain: {error}"))?;
    clustering
        .run_clustering_step()
        .map_err(|error| format!("Propagate strain: {error}"))?;
    assert!(close(
        clustering
            .get_strain(1)
            .map_err(|error| format!("Get child strain: {error}"))?,
        0.4,
        1e-12
    ));

    let mut damage = FRigidClustering::new();
    damage
        .add_cluster_node(10, 10.)
        .map_err(|error| format!("Add damage root: {error}"))?;
    damage
        .add_cluster_node(11, 0.5)
        .map_err(|error| format!("Add damage child: {error}"))?;
    damage
        .add_child(0, 1)
        .map_err(|error| format!("Add damage link: {error}"))?;
    damage
        .set_external_strain(11, 0.6)
        .map_err(|error| format!("Set damage strain: {error}"))?;
    let events = damage
        .run_clustering_step()
        .map_err(|error| format!("Run damage step: {error}"))?;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].particle, 11);
    assert!(
        damage
            .get_children(10)
            .map_err(|error| format!("Get damage children: {error}"))?
            .is_empty()
    );

    let mut invalid = FRigidClustering::new();
    invalid
        .add_cluster_node(20, 1.)
        .map_err(|error| format!("Add invalid node: {error}"))?;
    invalid
        .add_cluster_node(21, 1.)
        .map_err(|error| format!("Add invalid node: {error}"))?;
    assert!(invalid.add_cluster_node(20, 1.).is_err());
    assert!(invalid.add_child(0, 0).is_err());
    valid_add_cycle(&mut invalid)?;
    assert!(invalid.create_node_connection(0, 0, 1.).is_err());
    assert!(invalid.create_node_connection(0, 2, 1.).is_err());
    assert!(invalid.remove_node_connection(0, 9).is_err());
    assert!(invalid.set_external_strain(9, 1.).is_err());
    Ok(())
}

/// Verify adding a reverse child link is rejected as a cycle.
fn valid_add_cycle(clustering: &mut FRigidClustering) -> Result<(), String> {
    clustering
        .add_child(0, 1)
        .map_err(|error| format!("Add cycle link: {error}"))?;
    assert!(clustering.add_child(1, 0).is_err());
    assert_eq!(
        clustering
            .get_parent(21)
            .map_err(|error| format!("Get cycle parent: {error}"))?,
        Some(20)
    );
    Ok(())
}

/// Verify cluster mass properties and inertia operations.
fn clustering_algorithms() -> Result<(), String> {
    let shape = FCollisionShape::sphere(0.5).map_err(|error| format!("Build sphere: {error}"))?;
    let mut particles = FPBDRigidParticles::new();
    particles
        .add_dynamic(shape.clone(), 1., [0., 0., 0.], identity())
        .map_err(|error| format!("Add child: {error}"))?;
    particles
        .add_dynamic(shape, 3., [2., 0., 0.], identity())
        .map_err(|error| format!("Add child: {error}"))?;
    let (mass, center, inertia) = update_cluster_mass_properties(&particles, &[0, 1])
        .map_err(|error| format!("Compute cluster mass: {error}"))?;
    assert!(close(mass, 4., 1e-9));
    assert!(close(center[0], 1.5, 1e-9));
    assert!(close(inertia[0][0], 0.4, 1e-9));
    assert!(close(inertia[1][1], 3.4, 1e-9));
    assert!(close(inertia[2][2], 3.4, 1e-9));
    assert!(close(inertia[0][1], 0., 1e-9));
    let adjusted = adjust_cluster_inertia(
        [[1., 2., 3.], [2., 4., 5.], [3., 5., 6.]],
        EInertiaOperations::LocalInertiaDropOffDiagonalTerms,
    );
    assert_eq!(adjusted, [[1., 0., 0.], [0., 4., 0.], [0., 0., 6.]]);
    let unchanged = adjust_cluster_inertia(
        [[1., 2., 3.], [2., 4., 5.], [3., 5., 6.]],
        EInertiaOperations::None,
    );
    assert_eq!(unchanged, [[1., 2., 3.], [2., 4., 5.], [3., 5., 6.]]);
    let (new_position, new_offset) = move_cluster_to_mass_offset(
        [1., 0., 0.],
        identity(),
        [0., 2., 0.],
        EMassOffsetType::Position,
    );
    assert_eq!(new_position, [1., 2., 0.]);
    assert_eq!(new_offset, [0.; 3]);
    let (unchanged_position, unchanged_offset) = move_cluster_to_mass_offset(
        [1., 0., 0.],
        identity(),
        [0., 2., 0.],
        EMassOffsetType::None,
    );
    assert_eq!(unchanged_position, [1., 0., 0.]);
    assert_eq!(unchanged_offset, [0., 2., 0.]);
    assert_eq!(EMassOffsetType::Position.bits(), 1);
    assert_eq!(
        EInertiaOperations::LocalInertiaDropOffDiagonalTerms.bits(),
        1
    );
    assert!(update_cluster_mass_properties(&particles, &[]).is_err());
    assert!(update_cluster_mass_properties(&particles, &[9]).is_err());
    let mut static_particles = FPBDRigidParticles::new();
    static_particles
        .add_static(
            FCollisionShape::sphere(0.5).map_err(|error| format!("Build static: {error}"))?,
            [0.; 3],
            identity(),
        )
        .map_err(|error| format!("Add static: {error}"))?;
    assert!(update_cluster_mass_properties(&static_particles, &[0]).is_err());
    Ok(())
}

/// Verify cluster union creation, deferred operations and child reparenting.
fn cluster_union_manager() -> Result<(), String> {
    let mut manager = FClusterUnionManager::new();
    let first = manager
        .create_cluster_union(FClusterUnionCreationParameters::default())
        .map_err(|error| format!("Create cluster union: {error}"))?;
    assert_eq!(first, 0);
    let explicit = FClusterUnionCreationParameters {
        explicit_index: 5,
        gravity_group_override: 3,
        ..Default::default()
    };
    let second = manager
        .create_cluster_union(explicit)
        .map_err(|error| format!("Create explicit cluster union: {error}"))?;
    assert_eq!(second, 5);
    assert!(manager.create_cluster_union(explicit).is_err());
    assert!(
        manager
            .get_cluster_union(second)
            .ok_or("Missing explicit cluster union")?
            .is_gravity_override_set()
    );
    let properties = FClusterUnionParticleProperties {
        is_auxiliary_particle: true,
        edges_are_generated: false,
    };
    manager
        .add_particle_to_cluster_union(first, 11, properties)
        .map_err(|error| format!("Add child to union: {error}"))?;
    manager
        .add_particle_to_cluster_union(first, 11, properties)
        .map_err(|error| format!("Add duplicate child: {error}"))?;
    assert_eq!(
        manager
            .get_cluster_union(first)
            .ok_or("Missing cluster union")?
            .get_children(),
        &[11]
    );
    manager
        .queue_operation(
            first,
            EClusterUnionOperation::Add,
            vec![12],
            EClusterUnionOperationTiming::Defer,
        )
        .map_err(|error| format!("Queue add: {error}"))?;
    manager
        .queue_operation(
            first,
            EClusterUnionOperation::Remove,
            vec![11],
            EClusterUnionOperationTiming::Defer,
        )
        .map_err(|error| format!("Queue remove: {error}"))?;
    assert_eq!(manager.pending_operation_count(), 2);
    manager
        .flush_pending_operations()
        .map_err(|error| format!("Flush operations: {error}"))?;
    assert_eq!(manager.pending_operation_count(), 0);
    assert_eq!(
        manager
            .get_cluster_union(first)
            .ok_or("Missing cluster union")?
            .get_children(),
        &[12]
    );
    manager
        .queue_operation(
            second,
            EClusterUnionOperation::UpdateChildToParent,
            vec![12],
            EClusterUnionOperationTiming::Immediate,
        )
        .map_err(|error| format!("Reparent child: {error}"))?;
    assert!(
        manager
            .get_cluster_union(first)
            .ok_or("Missing cluster union")?
            .get_children()
            .is_empty()
    );
    assert_eq!(
        manager
            .get_cluster_union(second)
            .ok_or("Missing explicit cluster union")?
            .get_children(),
        &[12]
    );
    manager
        .queue_operation(
            second,
            EClusterUnionOperation::Remove,
            vec![12],
            EClusterUnionOperationTiming::Never,
        )
        .map_err(|error| format!("Ignore never operation: {error}"))?;
    assert_eq!(manager.pending_operation_count(), 0);
    assert!(
        manager
            .queue_operation(
                9,
                EClusterUnionOperation::Add,
                vec![1],
                EClusterUnionOperationTiming::Immediate
            )
            .is_err()
    );
    assert!(manager.remove_particle_from_cluster_union(9, 1).is_err());
    assert!(
        manager
            .add_particle_to_cluster_union(9, 1, properties)
            .is_err()
    );
    Ok(())
}

/// Run all Cluster Union and destruction unit checks.
pub fn run() -> Result<(), String> {
    cluster_types().map_err(|error| format!("Cluster types: {error}"))?;
    clustering_fracture().map_err(|error| format!("Cluster fracture: {error}"))?;
    clustering_algorithms().map_err(|error| format!("Cluster algorithms: {error}"))?;
    cluster_union_manager().map_err(|error| format!("Cluster union manager: {error}"))?;
    Ok(())
}
