use geometry_core::convex_hull2::FConvexHull2d;
use geometry_core::dynamic_mesh3::FDynamicMesh3;
use geometry_core::dynamic_mesh3_edits::FDynamicMeshEdits;
use geometry_core::dynamic_mesh3_queries::FDynamicMeshQueries;
use geometry_core::exact_predicates::FExactPredicates;
use geometry_core::generators_disc_mesh_generator::FDiscMeshGenerator;
use geometry_core::generators_marching_cubes::FMarchingCubes;
use geometry_core::generators_rectangle_mesh_generator::FRectangleMeshGenerator;
use geometry_core::generators_stair_generator::FStairGenerator;
use geometry_core::index_util::FIndex3i;
use geometry_core::math_util::FAxisAlignedBox3d;
use geometry_core::mesh_boundary_loops::FMeshBoundaryLoops;
use geometry_core::mesh_normals::FMeshNormals;
use geometry_core::operations_mesh_boolean::fast_winding_number;
use geometry_core::parameterization_box_packing::pack_boxes_in_domain;
use geometry_core::polygon_triangulation::triangulate_simple_polygon_2d;
use geometry_core::selections_mesh_connected_components::FMeshConnectedComponents;
use geometry_core::spatial_sparse_dynamic_octree3::FSparseDynamicOctree3;
use geometry_core::spatial_z_order_curve_points::FZOrderCurvePoints;

/// Verify GeometryCore exact predicates, compgeom, DynamicMesh3, generators, booleans and spatial structures.
pub fn run() -> Result<(), String> {
    verify_predicates_and_compgeom()?;
    verify_dynamic_mesh_and_topology()?;
    verify_generators_and_booleans()?;
    verify_spatial_and_packing()?;
    Ok(())
}

/// Verify Shewchuk exact predicates, 2D convex hull, and polygon triangulation.
fn verify_predicates_and_compgeom() -> Result<(), String> {
    let o2 = FExactPredicates::orient2d([0.0, 0.0], [1.0, 0.0], [0.0, 1.0]);
    if o2 <= 0.0 {
        return Err(format!("Expected positive orient2, got {o2}"));
    }
    let o3 = FExactPredicates::orient3d(
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    if o3 == 0.0 {
        return Err("Expected non-zero orient3 for non-coplanar tetrahedron".to_string());
    }
    let ic = FExactPredicates::incircle([0.0, 0.0], [2.0, 0.0], [1.0, 2.0], [1.0, 0.5]);
    if ic <= 0.0 {
        return Err(format!(
            "Expected interior point inside circumcircle, got {ic}"
        ));
    }

    let pts = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0], [1.0, 1.0]];
    let mut hull = FConvexHull2d::default();
    if !hull.solve(&pts) || hull.hull_indices.len() != 4 {
        return Err(format!(
            "Expected 4-vertex square hull, got {}",
            hull.hull_indices.len()
        ));
    }

    let tris = triangulate_simple_polygon_2d(
        &[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 2.0], [0.0, 1.0]],
        false,
    );
    if tris.len() != 3 {
        return Err(format!(
            "Expected 3 triangles for pentagon, got {}",
            tris.len()
        ));
    }
    Ok(())
}

/// Verify DynamicMesh3 edits, normals, boundary loops, and connected components.
fn verify_dynamic_mesh_and_topology() -> Result<(), String> {
    let mut rect = FRectangleMeshGenerator {
        width: 4.0,
        height: 4.0,
        width_vertex_count: 3,
        height_vertex_count: 3,
        ..FRectangleMeshGenerator::default()
    };
    let mut mesh = rect.generate().to_dynamic_mesh();
    if mesh.vertex_count != 9 || mesh.triangle_count != 8 {
        return Err(format!(
            "Unexpected rectangle mesh: v={} t={}",
            mesh.vertex_count, mesh.triangle_count
        ));
    }
    let (_, area) = FDynamicMeshQueries::get_volume_and_area(&mesh);
    if (area - 16.0).abs() > 1.0e-6 {
        return Err(format!("Expected rectangle area 16.0, got {area}"));
    }

    let mut loops = FMeshBoundaryLoops::default();
    loops.compute(&mesh);
    if loops.loops.len() != 1 || loops.loops[0].vertices.len() != 8 {
        return Err(format!(
            "Expected 1 boundary loop of 8 vertices, got {} loops",
            loops.loops.len()
        ));
    }

    let mut cc = FMeshConnectedComponents::default();
    cc.find_connected_triangles(&mesh, |_, _| true);
    if cc.num() != 1 || cc.components[0].indices.len() != 8 {
        return Err(format!("Expected 1 connected component, got {}", cc.num()));
    }

    let before_tris = mesh.triangle_count;
    let poke = FDynamicMeshEdits::poke_triangle(&mut mesh, 0, [1.0 / 3.0; 3]);
    if poke.is_none() || mesh.triangle_count != before_tris + 2 {
        return Err("Triangle poke did not increase triangle count by 2".to_string());
    }
    FMeshNormals::quick_compute_vertex_normals(&mut mesh, false);
    if mesh.vertex_normals.is_none() {
        return Err("Expected vertex normals after quick_compute_vertex_normals".to_string());
    }
    Ok(())
}

/// Verify procedural generators, Marching Cubes sphere isosurface, and exact winding numbers.
fn verify_generators_and_booleans() -> Result<(), String> {
    let mut disc = FDiscMeshGenerator {
        radius: 2.0,
        angle_samples: 12,
        radial_samples: 2,
        ..FDiscMeshGenerator::default()
    };
    let disc_mesh = disc.generate().to_dynamic_mesh();
    if disc_mesh.triangle_count != 36 {
        return Err(format!(
            "Expected 36 disc triangles, got {}",
            disc_mesh.triangle_count
        ));
    }

    let mut stairs = FStairGenerator {
        num_steps: 4,
        ..FStairGenerator::default()
    };
    let stair_mesh = stairs.generate().to_dynamic_mesh();
    if stair_mesh.triangle_count != 48 {
        return Err(format!(
            "Expected 48 triangles for 4-step stairs, got {}",
            stair_mesh.triangle_count
        ));
    }

    let mut mc = FMarchingCubes {
        cube_size: 0.5,
        iso_value: 0.0,
        bounds: FAxisAlignedBox3d {
            min: [-1.5; 3],
            max: [1.5; 3],
        },
        ..FMarchingCubes::default()
    };
    let sphere_mesh = mc
        .generate(|p| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - 1.0)
        .to_dynamic_mesh();
    if sphere_mesh.triangle_count < 24 {
        return Err(format!(
            "Expected marching cubes sphere mesh, got {} triangles",
            sphere_mesh.triangle_count
        ));
    }

    // Closed unit cube centered at origin for exact winding number check.
    let mut cube = FDynamicMesh3::default();
    let c = [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ];
    for p in c {
        cube.append_vertex(p);
    }
    let quads = [
        (0, 3, 2, 1),
        (4, 5, 6, 7),
        (0, 1, 5, 4),
        (2, 3, 7, 6),
        (0, 4, 7, 3),
        (1, 2, 6, 5),
    ];
    for (a, b, cc_v, d) in quads {
        cube.append_triangle(FIndex3i::new(a, b, cc_v), 0);
        cube.append_triangle(FIndex3i::new(a, cc_v, d), 0);
    }
    let wn_in = fast_winding_number(&cube, [0.0, 0.0, 0.0]).abs();
    let wn_out = fast_winding_number(&cube, [3.0, 0.0, 0.0]).abs();
    if (wn_in - 1.0).abs() > 1.0e-6 || wn_out > 1.0e-6 {
        return Err(format!(
            "Unexpected cube winding numbers: in={wn_in}, out={wn_out}"
        ));
    }
    Ok(())
}

/// Verify sparse octree range queries, Z-order sorting, and 2D shelf box packing.
fn verify_spatial_and_packing() -> Result<(), String> {
    let mut octree = FSparseDynamicOctree3::default();
    octree.insert_object(
        10,
        FAxisAlignedBox3d {
            min: [0.0, 0.0, 0.0],
            max: [1.0, 1.0, 1.0],
        },
    );
    octree.insert_object(
        20,
        FAxisAlignedBox3d {
            min: [50.0, 50.0, 50.0],
            max: [51.0, 51.0, 51.0],
        },
    );
    let hits = octree.range_query(&FAxisAlignedBox3d {
        min: [-1.0; 3],
        max: [2.0; 3],
    });
    if hits != vec![10] {
        return Err(format!("Unexpected octree range query hits: {hits:?}"));
    }

    let mut z = FZOrderCurvePoints::default();
    z.compute_3d(&[[2.0, 2.0, 2.0], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]]);
    if z.order != vec![1, 2, 0] {
        return Err(format!("Unexpected Morton 3D order: {:?}", z.order));
    }

    let packed = pack_boxes_in_domain(
        &[[0.4, 0.4], [0.4, 0.4], [0.4, 0.4], [0.4, 0.4]],
        0.02,
        1.0,
        1.0,
        16,
    );
    if packed.min_corners.len() != 4 || packed.scale <= 0.5 || packed.total_height > 1.0 {
        return Err(format!(
            "Unexpected box packing result: scale={}",
            packed.scale
        ));
    }
    Ok(())
}
