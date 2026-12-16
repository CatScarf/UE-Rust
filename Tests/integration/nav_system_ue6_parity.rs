//! White-box UE 6 algorithm parity tests for NavigationSystem (Recast voxelizer, erosion, regions, Detour A*, Simple Stupid Funnel string-pulling, navmesh raycast).

use navigation_system::nav_filters_navigation_query_filter::FNavigationQueryFilter;
use navigation_system::nav_mesh_p_impl_recast_nav_mesh::{
    FPImplRecastNavMesh, FRecastNavMeshTile, FRecastPoly,
};
use navigation_system::nav_mesh_recast_nav_mesh::ARecastNavMesh;
use navigation_system::nav_mesh_recast_nav_mesh_generator as recast_gen;
use navigation_system::navigation_system_types::FNavBox;

/// Run all NavigationSystem Recast/Detour white-box UE 6 parity tests.
pub fn run() -> Result<(), String> {
    verify_recast_voxelizer_slope_and_low_ceiling_parity()?;
    verify_recast_erosion_and_end_to_end_path_parity()?;
    verify_detour_funnel_string_pull_and_raycast_parity()?;
    Ok(())
}

/// Verify Recast heightfield triangle rasterization, slope filtering, and low-ceiling clearance filtering.
fn verify_recast_voxelizer_slope_and_low_ceiling_parity() -> Result<(), String> {
    let bounds = FNavBox::new([0.0, 0.0, -20.0], [200.0, 200.0, 200.0]);
    let mut hf = recast_gen::FRecastHeightfield::new(bounds, 20.0, 10.0)?;

    // Flat floor [0,200]x[0,200] at z=0 (walkable), steep 75-deg wall near x=100 (non-walkable),
    // and low ceiling slab [0,80]x[0,80] at z=40 (clearance 4 cells < walkable_height 10 -> filtered!).
    let verts = [
        [0.0, 0.0, 0.0],
        [200.0, 0.0, 0.0],
        [200.0, 200.0, 0.0],
        [0.0, 200.0, 0.0],
        // Low ceiling at z=40 over x in [0, 80], y in [0, 80]
        [0.0, 0.0, 40.0],
        [80.0, 0.0, 40.0],
        [80.0, 80.0, 40.0],
        [0.0, 80.0, 40.0],
        // Steep ramp (slope ~ 76 deg) at x in [120, 140], z rising from 0 to 80
        [120.0, 100.0, 0.0],
        [140.0, 100.0, 80.0],
        [140.0, 160.0, 80.0],
        [120.0, 160.0, 0.0],
    ];
    let tris = [
        [0, 1, 2],
        [0, 2, 3],
        [4, 5, 6],
        [4, 6, 7],
        [8, 9, 10],
        [8, 10, 11],
    ];
    hf.rasterize_triangles(&verts, &tris, 44.0);
    hf.filter_walkable_low_height_spans(10);

    // Under the low ceiling (cell 1, 1 -> world (30, 30)): floor span must be marked non-walkable.
    let under_ceiling = &hf.columns[hf.width + 1];
    if under_ceiling.is_empty() || under_ceiling[0].area != recast_gen::RC_NULL_AREA {
        return Err(format!(
            "Expected low-ceiling floor span to be RC_NULL_AREA, got {under_ceiling:?}"
        ));
    }
    // Open floor (cell 1, 7 -> world (30, 150)): must remain walkable.
    let open_floor = &hf.columns[7 * hf.width + 1];
    if open_floor.is_empty() || open_floor[0].area != recast_gen::RC_WALKABLE_AREA {
        return Err(format!(
            "Expected open floor span to remain walkable, got {open_floor:?}"
        ));
    }

    let mut chf = recast_gen::FRecastCompactHeightfield::build_from_heightfield(&hf, 10, 4);
    chf.build_distance_field();
    if chf.max_distance < 2 {
        return Err(format!(
            "Expected Chamfer distance field max_distance >= 2, got {}",
            chf.max_distance
        ));
    }
    Ok(())
}

/// Verify end-to-end Recast build_tile_from_geometry with erosion + A* pathfinding on a voxelized floor.
fn verify_recast_erosion_and_end_to_end_path_parity() -> Result<(), String> {
    let mut nav_mesh = ARecastNavMesh::default();
    let mut generator = recast_gen::FRecastNavMeshGenerator {
        config: recast_gen::FRecastBuildConfig {
            cell_size: 20.0,
            cell_height: 10.0,
            walkable_slope_angle_deg: 44.0,
            walkable_height_cells: 10,
            walkable_climb_cells: 4,
            walkable_radius_cells: 1,
            min_region_area: 4,
            max_simplification_error: 1.3,
        },
        ..recast_gen::FRecastNavMeshGenerator::default()
    };
    let bounds = FNavBox::new([0.0, 0.0, -20.0], [200.0, 200.0, 100.0]);
    let verts = [
        [0.0, 0.0, 0.0],
        [200.0, 0.0, 0.0],
        [200.0, 200.0, 0.0],
        [0.0, 200.0, 0.0],
    ];
    let tris = [[0, 1, 2], [0, 2, 3]];
    let poly_count =
        generator.build_tile_from_geometry(&mut nav_mesh, 0, 0, bounds, &verts, &tris)?;
    // 10x10 grid eroded by 1 cell on all 4 borders -> 8x8 = 64 interior walkable cells.
    if poly_count != 64 {
        return Err(format!(
            "Expected 64 eroded walkable quads on 10x10 floor, got {poly_count}"
        ));
    }
    let filter = FNavigationQueryFilter::default();
    let path = nav_mesh
        .recast_impl
        .find_path(
            [40.0, 40.0, 0.0],
            [160.0, 160.0, 0.0],
            [40.0, 40.0, 40.0],
            &filter,
            10_000.0,
        )
        .ok_or("Voxelized Recast navmesh failed to find diagonal path")?;
    let expected_len = 120.0f64.hypot(120.0);
    let actual_len = path.get_string_pulled_length(0);
    if !path.is_string_pulled || (actual_len - expected_len).abs() > 1e-3 {
        let pts: Vec<_> = path.base.path_points.iter().map(|p| p.location).collect();
        return Err(format!(
            "String-pulled open-floor path length mismatch: got {actual_len:.3}, expected {expected_len:.3}, pts={pts:?}"
        ));
    }
    Ok(())
}

/// Verify Detour Simple Stupid Funnel string-pulling hugs the exact inner corner of an L-corridor + navmesh raycast.
fn verify_detour_funnel_string_pull_and_raycast_parity() -> Result<(), String> {
    let mut recast = FPImplRecastNavMesh::default();
    let p0 = recast_gen::pack_poly_ref(0, 0, 0);
    let p1 = recast_gen::pack_poly_ref(0, 0, 1);
    let p2 = recast_gen::pack_poly_ref(0, 0, 2);

    // L-shaped corridor of 3 unit-100 quads:
    // p0: [0,100]x[0,100], p1: [100,200]x[0,100], p2: [100,200]x[100,200].
    // Inner corner is at (100, 100).
    let tile = FRecastNavMeshTile {
        tile_x: 0,
        tile_y: 0,
        tile_layer: 0,
        bounds: FNavBox::new([0.0, 0.0, -50.0], [200.0, 200.0, 50.0]),
        polys: vec![
            FRecastPoly {
                poly_ref: p0,
                vertices: vec![
                    [0.0, 0.0, 0.0],
                    [100.0, 0.0, 0.0],
                    [100.0, 100.0, 0.0],
                    [0.0, 100.0, 0.0],
                ],
                center: [50.0, 50.0, 0.0],
                neighbors: vec![p1],
                area_id: 0,
                flags: 1,
            },
            FRecastPoly {
                poly_ref: p1,
                vertices: vec![
                    [100.0, 0.0, 0.0],
                    [200.0, 0.0, 0.0],
                    [200.0, 100.0, 0.0],
                    [100.0, 100.0, 0.0],
                ],
                center: [150.0, 50.0, 0.0],
                neighbors: vec![p0, p2],
                area_id: 0,
                flags: 1,
            },
            FRecastPoly {
                poly_ref: p2,
                vertices: vec![
                    [100.0, 100.0, 0.0],
                    [200.0, 100.0, 0.0],
                    [200.0, 200.0, 0.0],
                    [100.0, 200.0, 0.0],
                ],
                center: [150.0, 150.0, 0.0],
                neighbors: vec![p1],
                area_id: 0,
                flags: 1,
            },
        ],
    };
    recast.add_tile(tile);

    let filter = FNavigationQueryFilter::default();
    let start = [10.0, 80.0, 0.0];
    let end = [120.0, 190.0, 0.0];
    let path = recast
        .find_path(start, end, [50.0, 50.0, 50.0], &filter, 10_000.0)
        .ok_or("L-corridor pathfinding failed")?;

    // Shortest taut path goes (10,80) -> (100,100) -> (120,190).
    let expected_len = 90.0f64.hypot(20.0) + 20.0f64.hypot(90.0);
    let pulled_len = path.get_string_pulled_length(0);
    let last_mid = path
        .path_corridor_edges
        .last()
        .ok_or("Missing portal edges on L-corridor")?
        .get_middle_point();
    let tail_len = (end[0] - last_mid[0]).hypot(end[1] - last_mid[1]);
    let full_corridor_len = path.get_path_corridor_length(0) + tail_len;
    if (pulled_len - expected_len).abs() > 1e-4 {
        return Err(format!(
            "Detour funnel length mismatch around L-corner: got {pulled_len:.4}, expected {expected_len:.4}"
        ));
    }
    if pulled_len >= full_corridor_len {
        return Err(format!(
            "String-pulled path ({pulled_len:.2}) should be shorter than portal-midpoint corridor ({full_corridor_len:.2})"
        ));
    }

    // Raycast directly across the open horizontal leg (10,50) -> (190,50) must reach t=1.0 across p0->p1.
    let clear = recast
        .raycast_navmesh([10.0, 50.0, 0.0], [190.0, 50.0, 0.0], [50.0; 3], &filter)
        .ok_or("Open corridor raycast failed")?;
    if (clear.t - 1.0).abs() > 1e-6 || clear.visited_polys.len() != 2 {
        return Err(format!("Open navmesh raycast mismatch: {clear:?}"));
    }

    // Raycast from (50,50) straight north toward (50,150) must hit the wall at y=100 (t=0.5).
    let blocked = recast
        .raycast_navmesh([50.0, 50.0, 0.0], [50.0, 150.0, 0.0], [50.0; 3], &filter)
        .ok_or("Blocked wall raycast failed")?;
    if (blocked.t - 0.5).abs() > 1e-4 || (blocked.hit_point[1] - 100.0).abs() > 1e-3 {
        return Err(format!("Navmesh wall raycast hit mismatch: {blocked:?}"));
    }
    Ok(())
}
