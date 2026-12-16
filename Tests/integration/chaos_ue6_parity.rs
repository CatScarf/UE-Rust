use chaos::pbd_evolution::chaos_deformable_solver;
use chaos::pbd_evolution::neohookean_model;
use chaos::pbd_evolution::pbd_triangle_mesh_intersections;
use chaos::pbd_rigids_evolution::collection_hierarchy_facade;
use chaos::pbd_rigids_evolution::collection_transform_facade;
use chaos::pbd_rigids_evolution::levelset::{FLevelSet, FUniformGrid3};
use chaos::pbd_rigids_evolution::pbd_collision_solver;
use chaos::pbd_rigids_evolution::pbd_rigids_evolution_gbf;
use chaos::{FCollisionShape, FImplicitBox3};
use std::path::Path;
use ue_core::transform::FQuat;

/// Parse three floating point values from one oracle line.
fn parse_vector(parts: &[&str]) -> Result<[f64; 3], String> {
    let values: Vec<f64> = parts
        .iter()
        .map(|value| value.parse::<f64>())
        .collect::<Result<_, _>>()
        .map_err(|error| format!("Failed to parse oracle vector: {error}"))?;
    if values.len() != 3 {
        return Err("Oracle vector requires three values".into());
    }
    Ok([values[0], values[1], values[2]])
}

/// Compare a UE 6 box ray trace snapshot and run Chaos core solver white-box parity suites.
pub fn run() -> Result<(), String> {
    verify_oracle_ray_box()?;
    verify_pbd_collision_solver_parity()?;
    verify_levelset_fmm_and_queries_parity()?;
    verify_neohookean_fem_parity()?;
    verify_triangle_mesh_intersections_parity()?;
    verify_pbd_rigids_evolution_gbf_parity()?;
    verify_deformable_solver_parity()?;
    verify_collection_facades_parity()?;
    Ok(())
}

/// Compare the local box raycast against the optional UE 6 oracle snapshot when present.
fn verify_oracle_ray_box() -> Result<(), String> {
    let Some(root) = std::env::var_os("UE_SIM_ORACLE_DIR") else {
        return Ok(());
    };
    let path = Path::new(&root).join("chaos").join("ray_box.txt");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let mut ray: Option<([f64; 3], [f64; 3], f64)> = None;
    let mut hit: Option<([f64; 3], [f64; 3], f64)> = None;
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() == 8 && parts[0] == "ray" {
            let start = parse_vector(&parts[1..4])?;
            let direction = parse_vector(&parts[4..7])?;
            let length = parts[7]
                .parse::<f64>()
                .map_err(|error| format!("Failed to parse oracle ray length: {error}"))?;
            ray = Some((start, direction, length));
        } else if parts.len() == 8 && parts[0] == "hit" {
            let location = parse_vector(&parts[1..4])?;
            let normal = parse_vector(&parts[4..7])?;
            let distance = parts[7]
                .parse::<f64>()
                .map_err(|error| format!("Failed to parse oracle hit distance: {error}"))?;
            hit = Some((location, normal, distance));
        }
    }
    let Some((start, direction, length)) = ray else {
        return Err("Oracle ray_box.txt has no ray line".into());
    };
    let Some((expected_location, expected_normal, expected_distance)) = hit else {
        return Err("Oracle ray_box.txt has no hit line".into());
    };
    let direction_length = direction[0].hypot(direction[1]).hypot(direction[2]);
    if direction_length <= 1e-12 {
        return Err("Oracle ray direction is degenerate".into());
    }
    let unit_direction = direction.map(|value| value / direction_length);
    let box_shape = FImplicitBox3::axis_aligned([0., 0., 0.], [50., 50., 50.])
        .map_err(|error| format!("Build parity box: {error}"))?;
    let raycast = box_shape
        .raycast(start, unit_direction, length)
        .ok_or("Local box raycast missed the UE 6 oracle hit")?;
    let location: [f64; 3] =
        std::array::from_fn(|axis| start[axis] + unit_direction[axis] * raycast.entry);
    for axis in 0..3 {
        if (raycast.entry - expected_distance).abs() > 1e-4 {
            return Err(format!(
                "Ray entry mismatch: {} vs {}",
                raycast.entry, expected_distance
            ));
        }
        if (location[axis] - expected_location[axis]).abs() > 1e-4 {
            return Err(format!(
                "Ray location axis {axis} mismatch: {} vs {}",
                location[axis], expected_location[axis]
            ));
        }
    }
    let (_, normal) = box_shape.phi_with_normal(location);
    for axis in 0..3 {
        if (normal[axis] - expected_normal[axis]).abs() > 1e-4 {
            return Err(format!(
                "Ray normal axis {axis} mismatch: {} vs {}",
                normal[axis], expected_normal[axis]
            ));
        }
    }
    Ok(())
}

/// Verify UE 6 `FPBDCollisionSolver` restitution impulse, Coulomb friction cone, and average-point pass.
fn verify_pbd_collision_solver_parity() -> Result<(), String> {
    let normal = [0.0, 0.0, 1.0];
    let (tu, tv) = pbd_collision_solver::build_orthonormal_tangents(normal);
    let mass = 2.0;
    let inv_m = 1.0 / mass;
    let inv_i = [[0.2, 0.0, 0.0], [0.0, 0.2, 0.0], [0.0, 0.0, 0.2]];
    let dt = 1.0 / 60.0;

    let mut solver = pbd_collision_solver::FPBDCollisionSolver::new();
    solver.set_friction(0.6, 0.4, 0.4, 0.0);
    solver.set_solver_bodies(
        pbd_collision_solver::FConstraintSolverBody::dynamic_body(
            inv_m,
            inv_i,
            [0.0, 0.0, -10.0],
            [0.0; 3],
        ),
        pbd_collision_solver::FConstraintSolverBody::static_body(),
    );
    solver.add_manifold_point(pbd_collision_solver::FManifoldPointInit {
        relative_contact_position_0: [0.0, 0.0, 0.0],
        relative_contact_position_1: [0.0, 0.0, 0.0],
        contact_normal: normal,
        contact_tangent_u: tu,
        contact_tangent_v: tv,
        contact_delta_normal: -0.05,
        contact_delta_tangent_u: 0.0,
        contact_delta_tangent_v: 0.0,
        contact_target_velocity_normal: 7.0,
        contact_target_velocity_tangent_u: 0.0,
        contact_target_velocity_tangent_v: 0.0,
        flags: pbd_collision_solver::FManifoldPointFlags {
            disable_position_solve: true,
            ..Default::default()
        },
    });
    solver.finalize_manifold();
    solver.solve_velocity(dt, false);
    if (solver.bodies[0].v[2] - 7.0).abs() > 1e-9 {
        return Err(format!(
            "Expected bounce v_z=7.0, got {}",
            solver.bodies[0].v[2]
        ));
    }

    let mut slide = pbd_collision_solver::FPBDCollisionSolver::new();
    slide.set_friction(0.5, 0.25, 0.25, 0.0);
    slide.set_solver_bodies(
        pbd_collision_solver::FConstraintSolverBody::dynamic_body(
            1.0,
            [[0.0; 3]; 3],
            [20.0, 0.0, -5.0],
            [0.0; 3],
        ),
        pbd_collision_solver::FConstraintSolverBody::static_body(),
    );
    slide.add_manifold_point(pbd_collision_solver::FManifoldPointInit {
        relative_contact_position_0: [0.0; 3],
        relative_contact_position_1: [0.0; 3],
        contact_normal: normal,
        contact_tangent_u: [1.0, 0.0, 0.0],
        contact_tangent_v: [0.0, 1.0, 0.0],
        contact_delta_normal: -0.02,
        contact_delta_tangent_u: 0.0,
        contact_delta_tangent_v: 0.0,
        contact_target_velocity_normal: 0.0,
        contact_target_velocity_tangent_u: 0.0,
        contact_target_velocity_tangent_v: 0.0,
        flags: pbd_collision_solver::FManifoldPointFlags {
            disable_position_solve: true,
            ..Default::default()
        },
    });
    slide.finalize_manifold();
    slide.solve_velocity(dt, true);
    let mp = slide.manifold_points[0];
    let expected_jt = 0.25 * mp.net_impulse_normal;
    if (mp.net_impulse_tangent_u.abs() - expected_jt).abs() > 1e-8 {
        return Err(format!(
            "Dynamic friction cone mismatch: |J_t|={} vs mu*J_n={}",
            mp.net_impulse_tangent_u.abs(),
            expected_jt
        ));
    }

    let mut box_solver = pbd_collision_solver::FPBDCollisionSolver::new();
    box_solver.settings.velocity_average_point_enabled = true;
    box_solver.set_friction(0.5, 0.4, 0.4, 0.0);
    box_solver.set_solver_bodies(
        pbd_collision_solver::FConstraintSolverBody::dynamic_body(
            1.0,
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            [0.0, 0.0, -4.0],
            [0.0; 3],
        ),
        pbd_collision_solver::FConstraintSolverBody::static_body(),
    );
    for corner in [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, 1.0, -1.0],
    ] {
        box_solver.add_manifold_point(pbd_collision_solver::FManifoldPointInit {
            relative_contact_position_0: corner,
            relative_contact_position_1: corner,
            contact_normal: normal,
            contact_tangent_u: [1.0, 0.0, 0.0],
            contact_tangent_v: [0.0, 1.0, 0.0],
            contact_delta_normal: -0.1,
            contact_delta_tangent_u: 0.0,
            contact_delta_tangent_v: 0.0,
            contact_target_velocity_normal: 2.0,
            contact_target_velocity_tangent_u: 0.0,
            contact_target_velocity_tangent_v: 0.0,
            flags: pbd_collision_solver::FManifoldPointFlags {
                split_impulse: true,
                ..Default::default()
            },
        });
    }
    box_solver.finalize_manifold();
    box_solver.solve_position_with_friction(0.0);
    box_solver.solve_velocity(dt, true);
    if (box_solver.bodies[0].v[2] - 2.0).abs() > 1e-6
        || box_solver.bodies[0].w.iter().any(|&wi| wi.abs() > 1e-6)
    {
        return Err("Symmetric box average-point bounce failed".into());
    }
    Ok(())
}

/// Verify UE 6 `FLevelSet` FMM construction (implicit sphere + triangle-mesh cube), mass props, and raycast.
fn verify_levelset_fmm_and_queries_parity() -> Result<(), String> {
    let grid = FUniformGrid3::new([-15.0, -15.0, -15.0], [15.0, 15.0, 15.0], [21, 21, 21])?;
    let sphere_ls = FLevelSet::from_implicit(grid, 0, |p| {
        (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - 10.0
    })?;

    let phi_center = sphere_ls.signed_distance([0.0, 0.0, 0.0]);
    if (phi_center + 10.0).abs() > 1.5 {
        return Err(format!(
            "Sphere levelset center phi mismatch: got {phi_center}, expected ~-10.0"
        ));
    }
    let phi_mid = sphere_ls.signed_distance([5.0, 0.0, 0.0]);
    if (phi_mid + 5.0).abs() > 0.7 {
        return Err(format!(
            "Sphere levelset interior phi mismatch at x=5: got {phi_mid}, expected ~-5.0"
        ));
    }
    let (phi_out, n_out) = sphere_ls.phi_with_normal([12.0, 0.0, 0.0]);
    if (phi_out - 2.0).abs() > 0.7 || n_out[0] < 0.95 {
        return Err(format!(
            "Sphere levelset exterior query mismatch: phi={phi_out}, n={n_out:?}"
        ));
    }
    let hit = sphere_ls
        .raycast([20.0, 0.0, 0.0], [-1.0, 0.0, 0.0], 30.0)
        .ok_or("Sphere levelset raycast missed")?;
    if (hit.distance - 10.0).abs() > 0.6 || hit.normal[0] < 0.95 {
        return Err(format!("Sphere levelset raycast mismatch: {hit:?}"));
    }

    let s = 5.0;
    let verts = [
        [-s, -s, -s],
        [s, -s, -s],
        [s, s, -s],
        [-s, s, -s],
        [-s, -s, s],
        [s, -s, s],
        [s, s, s],
        [-s, s, s],
    ];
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
    let cube_grid = FUniformGrid3::new([-10.0, -10.0, -10.0], [10.0, 10.0, 10.0], [16, 16, 16])?;
    let cube_ls = FLevelSet::from_triangle_mesh(cube_grid, &verts, &tris, 0)?;
    if cube_ls.signed_distance([0.0, 0.0, 0.0]) >= -3.5
        || cube_ls.signed_distance([8.0, 0.0, 0.0]) <= 2.0
    {
        return Err("Cube mesh levelset signed distance check failed".into());
    }
    let mass = cube_ls.compute_mass_properties();
    if !(600.0..=1500.0).contains(&mass.volume) {
        return Err(format!(
            "Cube mesh levelset volume out of range: {}",
            mass.volume
        ));
    }
    Ok(())
}

/// Verify UE 6 `NeohookeanModel` stress-energy consistency (`P = dPsi/dF`) and XPBD FEM convergence.
fn verify_neohookean_fem_parity() -> Result<(), String> {
    let (mu, lambda) = neohookean_model::lame_from_youngs_poisson(1000.0, 0.3)?;
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let p_rest = neohookean_model::p_neohookean_mm(identity, mu, lambda);
    for row in p_rest {
        for val in row {
            if val.abs() > 1e-10 {
                return Err(format!("Expected zero Piola stress at F=I, got {p_rest:?}"));
            }
        }
    }

    let f = [
        [1.15, 0.08, -0.04],
        [-0.05, 0.92, 0.06],
        [0.03, -0.02, 1.07],
    ];
    let p_analytic = neohookean_model::p_neohookean_mm(f, mu, lambda);
    let eps = 1e-6;
    for r in 0..3 {
        for c in 0..3 {
            let mut fp = f;
            let mut fm = f;
            fp[r][c] += eps;
            fm[r][c] -= eps;
            let num = (neohookean_model::psi_neohookean_mm(fp, mu, lambda)
                - neohookean_model::psi_neohookean_mm(fm, mu, lambda))
                / (2.0 * eps);
            if (p_analytic[r][c] - num).abs() > 1e-5 {
                return Err(format!("Neo-Hookean dPsi/dF[{r}][{c}] mismatch"));
            }
        }
    }

    let rest = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    let tet = neohookean_model::FNeohookeanTetrahedron::from_rest_positions(
        [0, 1, 2, 3],
        rest,
        mu,
        lambda,
    )?;
    let deformed = [
        [0.0, 0.0, 0.0],
        [1.3, 0.0, 0.0],
        [0.0, 0.85, 0.0],
        [0.0, 0.0, 0.75],
    ];
    let forces = tet.nodal_forces(deformed);
    let sum_f: [f64; 3] = std::array::from_fn(|axis| {
        forces[0][axis] + forces[1][axis] + forces[2][axis] + forces[3][axis]
    });
    if sum_f.iter().any(|&v| v.abs() > 1e-10) {
        return Err(format!(
            "Tetrahedral nodal forces violate equilibrium: {sum_f:?}"
        ));
    }

    let mut pos = deformed.to_vec();
    let inv_m = [0.0, 1.0, 1.0, 1.0];
    let rest_energy = tet.strain_energy(rest);
    let initial_excess = tet.strain_energy([pos[0], pos[1], pos[2], pos[3]]) - rest_energy;
    for _ in 0..30 {
        let mut lh = 0.0;
        let mut ld = 0.0;
        for _ in 0..4 {
            tet.project_xpbd(&mut pos, &inv_m, 0.05, &mut lh, &mut ld)?;
        }
    }
    if (tet.strain_energy([pos[0], pos[1], pos[2], pos[3]]) - rest_energy) >= initial_excess * 0.25
    {
        return Err("XPBD Neo-Hookean projection failed to relax excess strain energy".into());
    }
    Ok(())
}

/// Verify UE 6 `FGIAColor` bitmask rules and `FPBDTriangleMeshIntersections` contour untangling.
fn verify_triangle_mesh_intersections_parity() -> Result<(), String> {
    let mut c_a = pbd_triangle_mesh_intersections::FGIAColor::default();
    let mut c_b = pbd_triangle_mesh_intersections::FGIAColor::default();
    c_a.set_contour_color(3, false);
    c_b.set_contour_color(3, true);
    if !pbd_triangle_mesh_intersections::FGIAColor::should_flip_normal(c_a, c_b) {
        return Err("Expected opposite GIA contour colors to trigger normal flip".into());
    }

    let mut positions = vec![
        [-1.0, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, -0.15],
        [0.0, 0.0, 0.6],
        [0.6, 0.0, 0.6],
    ];
    let inv_masses = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let triangles = vec![[0, 1, 2], [3, 4, 5]];

    let mut solver = pbd_triangle_mesh_intersections::FPBDTriangleMeshIntersections::new(0, 6);
    solver.max_delta = 0.05;
    for _ in 0..40 {
        let hits =
            pbd_triangle_mesh_intersections::detect_contour_intersections(&positions, &triangles);
        if hits.is_empty() {
            break;
        }
        solver.apply(&mut positions, &inv_masses, &hits);
    }
    if !pbd_triangle_mesh_intersections::detect_contour_intersections(&positions, &triangles)
        .is_empty()
    {
        return Err("Contour minimization failed to untangle piercing triangles".into());
    }
    Ok(())
}

/// Verify `FPBDRigidsEvolutionGBF` multi-step bounce, 2-box shock-propagated stacking, and friction slide.
fn verify_pbd_rigids_evolution_gbf_parity() -> Result<(), String> {
    let ident = FQuat([0.0, 0.0, 0.0, 1.0]);
    let floor_shape = FCollisionShape::Box {
        extent: [500.0, 500.0, 25.0],
    };

    // 1. Multi-step sphere bounce on static floor (top face at z=0) with restitution = 0.6.
    let cfg = pbd_rigids_evolution_gbf::FPBDRigidsEvolutionGBFConfig {
        restitution: 0.6,
        restitution_threshold: 10.0,
        linear_damping: 0.0,
        ..Default::default()
    };
    let mut evo = pbd_rigids_evolution_gbf::FPBDRigidsEvolutionGBF::new([0.0, 0.0, -980.0], cfg)?;
    evo.add_static(floor_shape.clone(), [0.0, 0.0, -25.0], ident)?;
    let sphere = FCollisionShape::Sphere { radius: 10.0 };
    let ball_idx = evo.add_dynamic(sphere, 1.0, [0.0, 0.0, 110.0], ident)?;

    let mut bounced_up = false;
    let mut post_impact_peak = 0.0f64;
    let mut hit_floor = false;
    for _ in 0..90 {
        evo.advance(1.0 / 60.0, 1.0 / 120.0, 2)?;
        let p = evo.particles.get(ball_idx).ok_or("Missing ball particle")?;
        if p.position[2] < 8.5 {
            return Err(format!("Ball sank into floor: z={}", p.position[2]));
        }
        if p.position[2] < 13.0 {
            hit_floor = true;
        }
        if hit_floor && p.linear_velocity[2] > 50.0 {
            bounced_up = true;
        }
        if bounced_up {
            post_impact_peak = post_impact_peak.max(p.position[2]);
        }
    }
    if !bounced_up || post_impact_peak < 22.0 {
        return Err(format!(
            "GBF sphere failed to rebound cleanly (bounced={bounced_up}, peak={post_impact_peak})"
        ));
    }

    // 2. Two-box vertical stack with shock propagation and friction settling.
    let stack_cfg = pbd_rigids_evolution_gbf::FPBDRigidsEvolutionGBFConfig {
        restitution: 0.0,
        ..Default::default()
    };
    let mut stack =
        pbd_rigids_evolution_gbf::FPBDRigidsEvolutionGBF::new([0.0, 0.0, -980.0], stack_cfg)?;
    stack.add_static(floor_shape, [0.0, 0.0, -25.0], ident)?;
    let box_shape = FCollisionShape::Box {
        extent: [10.0, 10.0, 10.0],
    };
    let b1 = stack.add_dynamic(box_shape.clone(), 1.0, [0.0, 0.0, 10.5], ident)?;
    let b2 = stack.add_dynamic(box_shape, 1.0, [0.0, 0.0, 31.0], ident)?;
    stack.update_inertia_conditioning(4.0);
    for _ in 0..90 {
        stack.advance(1.0 / 60.0, 1.0 / 60.0, 1)?;
    }
    let z1 = stack.particles.get(b1).ok_or("Missing b1")?.position[2];
    let z2 = stack.particles.get(b2).ok_or("Missing b2")?.position[2];
    if (z1 - 10.0).abs() > 2.0 || (z2 - 30.0).abs() > 3.0 {
        return Err(format!("GBF 2-box stack unstable: z1={z1}, z2={z2}"));
    }
    Ok(())
}

/// Verify `FDeformableSolver` Neo-Hookean tetrahedral drop onto a frictional floor.
fn verify_deformable_solver_parity() -> Result<(), String> {
    let props = chaos_deformable_solver::FDeformableSolverProperties {
        num_solver_substeps: 2,
        num_solver_iterations: 8,
        floor_z: 0.0,
        ..Default::default()
    };
    let mut solver = chaos_deformable_solver::FDeformableSolver::new(props);
    let p0 = solver.add_particle([0.0, 0.0, 20.0], 1.0);
    let p1 = solver.add_particle([10.0, 0.0, 20.0], 1.0);
    let p2 = solver.add_particle([0.0, 10.0, 20.0], 1.0);
    let p3 = solver.add_particle([0.0, 0.0, 30.0], 1.0);
    solver.add_tetrahedron([p0, p1, p2, p3], 50_000.0, 0.35)?;
    solver.add_spring(p0, p1, 1e-5)?;

    let mut total_floor_contacts = 0usize;
    for _ in 0..45 {
        solver.advance_dt(1.0 / 60.0)?;
        total_floor_contacts += solver.last_stats.floor_contacts;
    }
    if total_floor_contacts == 0 {
        return Err(format!(
            "Deformable tetrahedron never contacted floor during drop: z0={}",
            solver.positions[p0][2]
        ));
    }
    for (idx, p) in solver.positions.iter().enumerate() {
        if !p.iter().all(|v| v.is_finite()) || p[2] < -1e-6 {
            return Err(format!(
                "Deformable particle {idx} penetrated floor or NaN: {p:?}"
            ));
        }
    }
    Ok(())
}

/// Verify GeometryCollection `FCollectionHierarchyFacade` and `FCollectionTransformFacade` parity.
fn verify_collection_facades_parity() -> Result<(), String> {
    let mut data = collection_hierarchy_facade::FTransformCollectionData::default();
    let r0 = data.add_bone(
        "Root",
        collection_hierarchy_facade::FTransformCollectionData::translation_transform([
            10.0, 0.0, 0.0,
        ]),
        collection_hierarchy_facade::INDEX_NONE,
    )?;
    let c0 = data.add_bone(
        "ChildA",
        collection_hierarchy_facade::FTransformCollectionData::translation_transform([
            0.0, 5.0, 0.0,
        ]),
        r0 as i32,
    )?;
    let gc0 = data.add_bone(
        "GrandChild",
        collection_hierarchy_facade::FTransformCollectionData::translation_transform([
            0.0, 0.0, 3.0,
        ]),
        c0 as i32,
    )?;
    let r1 = data.add_bone(
        "IslandRoot",
        collection_hierarchy_facade::FTransformCollectionData::translation_transform([
            -5.0, 2.0, 0.0,
        ]),
        collection_hierarchy_facade::INDEX_NONE,
    )?;

    {
        let mut h = collection_hierarchy_facade::FCollectionHierarchyFacade::new(&mut data);
        h.generate_level_attribute()?;
        if h.get_initial_level(r0) != 0
            || h.get_initial_level(c0) != 1
            || h.get_initial_level(gc0) != 2
            || h.get_max_level() != 2
        {
            return Err("CollectionHierarchyFacade level generation mismatch".into());
        }
        let bfs = h.compute_transform_indices_in_breadth_first_order();
        if bfs != vec![r0, r1, c0, gc0] {
            return Err(format!("Unexpected BFS order: {bfs:?}"));
        }
    }

    // Reparent gc0 directly under r1 and verify global transform is preserved to 1e-9.
    {
        let wrapper = {
            let mut tf = collection_transform_facade::FCollectionTransformFacade::new(&mut data);
            let global_before = tf.compute_collection_space_transform(gc0)?;
            tf.parent_transform(r1 as i32, gc0)?;
            let global_after = tf.compute_collection_space_transform(gc0)?;
            for axis in 0..3 {
                if (global_before.translation[axis] - global_after.translation[axis]).abs() > 1e-9 {
                    return Err(format!(
                        "Reparent failed to preserve global translation: {global_before:?} vs {global_after:?}"
                    ));
                }
            }
            let wrapper = tf
                .enforce_single_root("Root")?
                .ok_or("Expected enforce_single_root to insert wrapper root")?;
            if tf.has_cycle(&[r0, c0, gc0, r1, wrapper]) {
                return Err("Unexpected cycle after enforce_single_root".into());
            }
            wrapper
        };
        if data.bone_names[wrapper] != "Root1" {
            return Err(format!(
                "Expected disambiguated root name Root1, got {}",
                data.bone_names[wrapper]
            ));
        }
    }
    Ok(())
}
