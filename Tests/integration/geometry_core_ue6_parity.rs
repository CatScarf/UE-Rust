//! White-box UE 6 algorithm parity tests for GeometryCore (CSG Boolean, MarchingCubes, ConvexDecomposition3, MeshAABBTree3, PlanarSimplify).

use geometry_core::TMeshAABBTree3;
use geometry_core::convex_decomposition3::{
    FConvexDecomposition3, FConvexDecompositionSettings, FSphereCovering,
    convex_part_vs_sphere_overlap,
};
use geometry_core::dynamic_mesh3::FDynamicMesh3;
use geometry_core::dynamic_mesh3_queries::FDynamicMeshQueries;
use geometry_core::generators_marching_cubes::FMarchingCubes;
use geometry_core::index_util::FIndex3i;
use geometry_core::math_util::FMathd;
use geometry_core::operations_local_planar_simplify::FLocalPlanarSimplify;
use geometry_core::operations_mesh_boolean::{EBooleanOp, FMeshBoolean, fast_winding_number};

/// Run all GeometryCore white-box UE 6 algorithm parity tests.
pub fn run() -> Result<(), String> {
    verify_mesh_boolean_csg_parity()?;
    verify_marching_cubes_sphere_parity()?;
    verify_convex_decomposition_l_shape_parity()?;
    verify_mesh_aabb_tree_raycast_parity()?;
    verify_local_planar_simplify_parity()?;
    Ok(())
}

/// Build an outward-oriented closed axis-aligned box `[min, max]` as an `FDynamicMesh3`.
fn make_box_mesh(min: [f64; 3], max: [f64; 3]) -> FDynamicMesh3 {
    let mut mesh = FDynamicMesh3::default();
    let corners = [
        [min[0], min[1], min[2]],
        [max[0], min[1], min[2]],
        [max[0], max[1], min[2]],
        [min[0], max[1], min[2]],
        [min[0], min[1], max[2]],
        [max[0], min[1], max[2]],
        [max[0], max[1], max[2]],
        [min[0], max[1], max[2]],
    ];
    for c in corners {
        mesh.append_vertex(c);
    }
    let tris = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [1, 2, 6],
        [1, 6, 5],
        [3, 0, 4],
        [3, 4, 7],
    ];
    for [a, b, c] in tris {
        mesh.append_triangle(FIndex3i::new(a, b, c), 0);
    }
    mesh
}

/// Verify CSG Union, DifferenceAB, and Intersect winding-number classification on overlapping boxes.
fn verify_mesh_boolean_csg_parity() -> Result<(), String> {
    let box_a = make_box_mesh([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]);
    let box_b = make_box_mesh([1.0, 0.0, 0.0], [3.0, 2.0, 2.0]);

    let w_in = fast_winding_number(&box_a, [1.0, 1.0, 1.0]);
    let w_out = fast_winding_number(&box_a, [5.0, 1.0, 1.0]);
    if (w_in - 1.0).abs() > 1e-6 || w_out.abs() > 1e-6 {
        return Err(format!(
            "Exact winding number mismatch on box: inside={w_in}, outside={w_out}"
        ));
    }

    let mut op_union = FMeshBoolean {
        operation: EBooleanOp::Union,
        ..FMeshBoolean::default()
    };
    if !op_union.compute(&box_a, &box_b) || op_union.result.triangle_count == 0 {
        return Err("FMeshBoolean Union failed to produce triangles".into());
    }
    let mut op_diff = FMeshBoolean {
        operation: EBooleanOp::DifferenceAB,
        ..FMeshBoolean::default()
    };
    if !op_diff.compute(&box_a, &box_b) || op_diff.result.triangle_count == 0 {
        return Err("FMeshBoolean DifferenceAB failed to produce triangles".into());
    }
    let mut op_inter = FMeshBoolean {
        operation: EBooleanOp::Intersect,
        ..FMeshBoolean::default()
    };
    if !op_inter.compute(&box_a, &box_b) || op_inter.result.triangle_count == 0 {
        return Err("FMeshBoolean Intersect failed to produce triangles".into());
    }

    let w_u_left = fast_winding_number(&op_union.result, [0.5, 1.0, 1.0]);
    let w_u_right = fast_winding_number(&op_union.result, [2.5, 1.0, 1.0]);
    let w_d_left = fast_winding_number(&op_diff.result, [0.5, 1.0, 1.0]);
    let w_d_mid = fast_winding_number(&op_diff.result, [1.5, 1.0, 1.0]);
    let w_i_mid = fast_winding_number(&op_inter.result, [1.5, 1.0, 1.0]);
    let w_i_left = fast_winding_number(&op_inter.result, [0.5, 1.0, 1.0]);

    if w_u_left < 0.7 || w_u_right < 0.7 {
        return Err(format!(
            "CSG Union winding check failed: left={w_u_left}, right={w_u_right}"
        ));
    }
    if w_d_left < 0.7 || w_d_mid > 0.3 {
        return Err(format!(
            "CSG DifferenceAB winding check failed: left={w_d_left}, mid={w_d_mid}"
        ));
    }
    if w_i_mid < 0.7 || w_i_left > 0.3 {
        return Err(format!(
            "CSG Intersect winding check failed: mid={w_i_mid}, left={w_i_left}"
        ));
    }
    Ok(())
}

/// Verify `FMarchingCubes` sphere isosurface radius accuracy and total surface area `4*pi*r^2`.
fn verify_marching_cubes_sphere_parity() -> Result<(), String> {
    let radius = 4.0;
    let mut mc = FMarchingCubes {
        cube_size: 0.5,
        iso_value: 0.0,
        ..FMarchingCubes::default()
    };
    mc.bounds.min = [-5.0, -5.0, -5.0];
    mc.bounds.max = [5.0, 5.0, 5.0];
    let shape = mc.generate(|p| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - radius);
    if shape.vertices.is_empty() || shape.triangles.is_empty() {
        return Err("MarchingCubes produced empty sphere mesh".into());
    }
    for v in &shape.vertices {
        let r = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if (r - radius).abs() > 0.15 {
            return Err(format!(
                "MarchingCubes vertex radius mismatch: got {r}, expected {radius}"
            ));
        }
    }
    let mut area = 0.0;
    for t in &shape.triangles {
        let a = shape.vertices[t.a as usize];
        let b = shape.vertices[t.b as usize];
        let c = shape.vertices[t.c as usize];
        let cross = FMathd::cross3(FMathd::sub3(b, a), FMathd::sub3(c, a));
        area += 0.5 * FMathd::dot3(cross, cross).sqrt();
    }
    let expected_area = 4.0 * std::f64::consts::PI * radius * radius;
    if ((area - expected_area) / expected_area).abs() > 0.06 {
        return Err(format!(
            "MarchingCubes sphere surface area mismatch: got {area:.2}, expected {expected_area:.2}"
        ));
    }
    Ok(())
}

/// Verify `FConvexDecomposition3` splits a non-convex L-shape, lowers hull volume, and protects negative space.
fn verify_convex_decomposition_l_shape_parity() -> Result<(), String> {
    // Sample points on an L-shaped solid: [0,4]x[0,1]x[0,1] U [0,1]x[1,4]x[0,1] (volume = 7.0).
    let mut points = Vec::new();
    for ix in 0..=8 {
        for iy in 0..=8 {
            for iz in 0..=2 {
                let x = ix as f64 * 0.5;
                let y = iy as f64 * 0.5;
                let z = iz as f64 * 0.5;
                if y <= 1.0 + 1e-9 || x <= 1.0 + 1e-9 {
                    points.push([x, y, z]);
                }
            }
        }
    }

    let mut single = FConvexDecomposition3::default();
    let single_settings = FConvexDecompositionSettings {
        max_hulls: 1,
        max_splits: 0,
        ..FConvexDecompositionSettings::default()
    };
    single.compute_with_settings(&points, Some(7.0), &single_settings);
    let single_vol = single.total_hull_volume();
    if single_vol < 10.0 {
        return Err(format!(
            "Expected L-shape single convex hull volume > 10.0, got {single_vol}"
        ));
    }

    let mut neg = FSphereCovering::default();
    neg.add_sphere([2.75, 2.75, 0.5], 0.8);
    let split_settings = FConvexDecompositionSettings {
        max_hulls: 4,
        max_splits: 12,
        error_tolerance: 0.02,
        min_part_thickness: 0.1,
        candidate_planes_per_axis: 7,
        negative_space: neg,
    };
    let mut decomp = FConvexDecomposition3::default();
    let count = decomp.compute_with_settings(&points, Some(7.0), &split_settings);
    let split_vol = decomp.total_hull_volume();
    if count < 2 || split_vol >= single_vol * 0.85 {
        return Err(format!(
            "Convex decomposition failed to tighten L-shape hull volume: parts={count}, {single_vol:.2} -> {split_vol:.2}"
        ));
    }
    for part in &decomp.decompositions {
        if convex_part_vs_sphere_overlap(part, [2.75, 2.75, 0.5], 0.8) {
            return Err(
                "Convex decomposition violated protected negative-space sphere in L-notch".into(),
            );
        }
    }
    Ok(())
}

/// Verify `TMeshAABBTree3` nearest-hit ray intersection on a unit cube.
fn verify_mesh_aabb_tree_raycast_parity() -> Result<(), String> {
    let mesh = make_box_mesh([-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]);
    let mut faces: Vec<[[f32; 3]; 3]> = Vec::new();
    for tid in 0..mesh.max_triangle_id() {
        if mesh.is_triangle(tid) {
            let t = mesh.get_triangle(tid);
            let a = mesh.get_vertex(t.a);
            let b = mesh.get_vertex(t.b);
            let c = mesh.get_vertex(t.c);
            faces.push([
                [a[0] as f32, a[1] as f32, a[2] as f32],
                [b[0] as f32, b[1] as f32, b[2] as f32],
                [c[0] as f32, c[1] as f32, c[2] as f32],
            ]);
        }
    }
    let tree = TMeshAABBTree3::build(&faces);
    let ray_origin = [5.0f32, 0.2, -0.3];
    let ray_dir = [-1.0f32, 0.0, 0.0];
    let hit = tree
        .find_nearest_hit_triangle(ray_origin, ray_dir, 100.0, |fid| {
            ray_triangle_intersect(ray_origin, ray_dir, faces[fid])
        })
        .ok_or("TMeshAABBTree3 missed unit cube hit")?;
    if (hit.1 - 4.0).abs() > 1e-4 {
        return Err(format!(
            "TMeshAABBTree3 hit distance mismatch: got {}, expected 4.0",
            hit.1
        ));
    }
    let miss = tree.find_nearest_hit_triangle([5.0, 5.0, 5.0], [-1.0, 0.0, 0.0], 100.0, |fid| {
        ray_triangle_intersect([5.0, 5.0, 5.0], [-1.0, 0.0, 0.0], faces[fid])
    });
    if miss.is_some() {
        return Err("TMeshAABBTree3 reported false hit on exterior miss ray".into());
    }
    Ok(())
}

/// Moller-Trumbore ray-triangle intersection helper for BVH verification.
fn ray_triangle_intersect(origin: [f32; 3], dir: [f32; 3], tri: [[f32; 3]; 3]) -> Option<f32> {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let e1 = sub(tri[1], tri[0]);
    let e2 = sub(tri[2], tri[0]);
    let h = cross(dir, e2);
    let a = dot(e1, h);
    if a.abs() < 1e-7 {
        return None;
    }
    let f = 1.0 / a;
    let s = sub(origin, tri[0]);
    let u = f * dot(s, h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = f * dot(dir, q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * dot(e2, q);
    (t >= 0.0).then_some(t)
}

/// Verify `FLocalPlanarSimplify` reduces redundant interior flat edges while preserving orientation and area.
fn verify_local_planar_simplify_parity() -> Result<(), String> {
    let mut mesh = FDynamicMesh3::default();
    let n = 4usize;
    for y in 0..=n {
        for x in 0..=n {
            mesh.append_vertex([x as f64, y as f64, 0.0]);
        }
    }
    let stride = (n + 1) as i32;
    for y in 0..(n as i32) {
        for x in 0..(n as i32) {
            let v00 = y * stride + x;
            let v10 = v00 + 1;
            let v01 = v00 + stride;
            let v11 = v01 + 1;
            mesh.append_triangle(FIndex3i::new(v00, v10, v11), 0);
            mesh.append_triangle(FIndex3i::new(v00, v11, v01), 0);
        }
    }
    let initial_tris = mesh.triangle_count;
    let edges: Vec<i32> = (0..mesh.max_edge_id())
        .filter(|&e| mesh.is_edge(e))
        .collect();
    let simplifier = FLocalPlanarSimplify::default();
    let collapsed = simplifier.simplify_along_edges(&mut mesh, &edges);
    if collapsed == 0 || mesh.triangle_count >= initial_tris {
        return Err(format!(
            "FLocalPlanarSimplify failed to collapse interior flat edges (collapsed={collapsed})"
        ));
    }
    let mut area = 0.0;
    for tid in 0..mesh.max_triangle_id() {
        if !mesh.is_triangle(tid) {
            continue;
        }
        let nrm = FDynamicMeshQueries::get_tri_normal(&mesh, tid);
        if nrm[2] < 0.99 {
            return Err(format!("Planar simplify flipped triangle normal: {nrm:?}"));
        }
        let t = mesh.get_triangle(tid);
        let a = mesh.get_vertex(t.a);
        let b = mesh.get_vertex(t.b);
        let c = mesh.get_vertex(t.c);
        let cr = FMathd::cross3(FMathd::sub3(b, a), FMathd::sub3(c, a));
        area += 0.5 * FMathd::dot3(cr, cr).sqrt();
    }
    if (area - 16.0).abs() > 1e-6 {
        return Err(format!(
            "Planar simplify altered planar grid area: got {area}, expected 16.0"
        ));
    }
    Ok(())
}
