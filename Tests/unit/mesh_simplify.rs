use nanite_builder::cluster;

/// Build a tessellated patch with mirrored UVs and a directed locked boundary.
fn patch(side: u32) -> Result<cluster::FCluster, String> {
    let mut mesh = cluster::FMesh::default();
    for y in 0..=side {
        for x in 0..=side {
            let u = x as f32;
            let v = y as f32;
            mesh.vertices.push(cluster::FVertex {
                position: [u, v, if x == 2 && y == 2 { 0.5 } else { 0. }],
                attributes: [0., 0., 1., (u - 2.).abs(), v].into_iter().collect(),
            });
        }
    }
    for y in 0..side {
        for x in 0..side {
            let i = y * (side + 1) + x;
            for indices in [[i, i + 1, i + side + 2], [i, i + side + 2, i + side + 1]] {
                mesh.triangles.push(cluster::FTriangle {
                    vertices: indices.map(cluster::FVertexIndex),
                    material: if x < 2 { 7 } else { 11 },
                });
            }
        }
    }
    let mut edges = vec![0; 3 * mesh.triangles.len()];
    edges[0] = 2;
    cluster::FCluster::new(
        mesh,
        cluster::FVertexFormat {
            tex_coords: 1,
            ..Default::default()
        },
        edges,
    )
    .map_err(|e| format!("Build cluster test patch: {e}"))
}

/// Exercise constrained reduction, mirrored materials, stable compaction and fallback.
pub fn run() -> Result<(), String> {
    let settings = cluster::FClusterSettings {
        lerp_uvs: true,
        max_edge_length_factor: 0.,
        vertex_degree_cutoff: 0,
    };
    let source = patch(4).map_err(|e| format!("Construct adjacent leaves: {e}"))?;
    let groups = [
        (0..16).map(cluster::FTriangleIndex).collect(),
        (16..32).map(cluster::FTriangleIndex).collect(),
    ];
    let leaves = source
        .split(&groups)
        .map_err(|e| format!("Split patch: {e}"))?;
    assert!(leaves.iter().all(|c| c.external_edges.contains(&1)));
    let joined = cluster::FCluster::merge(&[&leaves[0], &leaves[1]])
        .map_err(|e| format!("Merge patch: {e}"))?;
    assert_eq!(joined.external_edges, source.external_edges);
    assert_eq!(joined.mesh.vertices.len(), source.mesh.vertices.len());
    let dag = nanite_builder::cluster_dag::FClusterDAG::reduce_mesh(leaves, settings)
        .map_err(|e| format!("Build patch hierarchy: {e}"))?;
    assert_eq!(dag.total_bounds, source.bounds);
    assert_eq!(dag.clusters().len(), 3);
    assert!(dag.group(dag.root).is_some_and(|g| g.root));
    assert!(
        dag.generating_group(dag.root)
            .is_some_and(|g| g.children.len() == 2)
    );
    let large = patch(9).map_err(|e| format!("Load graph partition fixture: {e}"))?;
    let hierarchy = nanite_builder::cluster_dag::FClusterDAG::build(large, settings)
        .map_err(|e| format!("Reduce partitioned patch: {e}"))?;
    assert!(
        hierarchy
            .cluster(hierarchy.root)
            .is_some_and(|c| c.mesh.triangles.len() <= 126)
    );
    assert!(
        dag.cluster(dag.root)
            .is_some_and(|c| c.external_edges.iter().all(|&n| n == 0))
    );
    let reduce = || {
        patch(4)
            .map_err(|e| format!("Load patch: {e}"))?
            .simplify_triangles(settings, 16, 0., 2)
            .map_err(|e| format!("Simplify patch: {e}"))
    };
    let (a, error) = reduce().map_err(|e| format!("First reduction: {e}"))?;
    let (b, other) = reduce().map_err(|e| format!("Replay reduction: {e}"))?;
    assert_eq!(a.mesh.vertices, b.mesh.vertices);
    assert_eq!(a.mesh.triangles, b.mesh.triangles);
    assert_eq!(error, other);
    assert!(error.is_finite() && a.mesh.triangles.len() <= 16);
    a.mesh
        .validate(5)
        .map_err(|e| format!("Validate reduced indices: {e}"))?;
    assert!(a.external_edges.contains(&2));
    for material in [7, 11] {
        assert!(a.mesh.triangles.iter().any(|t| t.material == material));
    }
    assert!(a.mesh.vertices.iter().all(|v| v.attributes[2] == 1.));
    let (last, loss) = a
        .simplify_triangles(settings, 0, 0., 0)
        .map_err(|e| format!("Restore largest source face: {e}"))?;
    assert_eq!(last.mesh.vertices.len(), 3);
    assert_eq!(last.mesh.triangles.len(), 1);
    assert!(loss > 0.);
    Ok(())
}
