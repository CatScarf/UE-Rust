use ue_core::transform::{FQuat, FTransform};
use ue_engine::instanced_static_mesh::{
    EProcMeshSliceCapOption, UKismetProceduralMeshLibrary, UProceduralMeshComponent,
};

/// Cut a scaled, rotated box through its center and check the opposing material caps.
pub(super) fn run() -> Result<(), String> {
    let mut mesh = UProceduralMeshComponent::default();
    let section = UKismetProceduralMeshLibrary::generate_box_mesh([32., 64., 16.])
        .map_err(|e| format!("Box input: {e}"))?;
    mesh.set_proc_mesh_section(0, section)
        .map_err(|e| format!("Install box: {e}"))?;
    let pose = FTransform {
        translation: [123., 46., -48.],
        rotation: FQuat::from_rotator([15., 75., 26.]),
        scale: [1.5, 2., 3.],
    };
    let cut = UKismetProceduralMeshLibrary::slice_procedural_mesh(
        &mut mesh,
        pose,
        pose.translation,
        pose.rotation.rotate([0., 0., 1.]),
        true,
        EProcMeshSliceCapOption::CreateNewSectionForCap,
    )
    .map_err(|e| format!("Cut transformed box: {e}"))?;
    assert_eq!(cut.cap_section, Some(1));
    assert_eq!(cut.other_material_indices, [Some(0), None]);
    let other = cut.other_half.ok_or("No detached box half")?;
    for (half, sign) in [(&mesh, 1.), (&other, -1.)] {
        let [body, cap] = half.sections() else {
            return Err("Expected body and cap".into());
        };
        assert_eq!(body.triangles().len(), 14);
        assert!(
            body.vertices()
                .iter()
                .all(|v| sign * v.position[2] >= -1e-9)
        );
        assert_eq!(cap.triangles().len(), 2);
        assert_eq!(cap.vertices().len(), 4);
        assert!(
            cap.vertices()
                .iter()
                .all(|v| v.position[2].abs() < 1e-9 && (v.normal[2] + sign).abs() < 1e-9)
        );
        let proxy = half.scene_proxy();
        assert_eq!(proxy.mesh.polygon_groups[14..], [1, 1]);
        assert_eq!(proxy.mesh.uv0.len(), 16);
    }
    convex_floor().map_err(|e| format!("Continuous contact: {e}"))
}

/// Sweep a tetrahedron through a thin floor at high speed and check filtering.
fn convex_floor() -> Result<(), String> {
    let points = [[-1., -1., 2.], [1., -1., 2.], [0., 1., 2.], [0., 0., 6.]];
    let indices =
        chaos::convex_builder::build(&points).map_err(|e| format!("Moving tetrahedron: {e}"))?;
    let query = chaos::FConvexSweep::new(&points, &indices, [0., 0., -1.])
        .map_err(|e| format!("Tetrahedron query: {e}"))?;
    let faces = [[[-10., -10., 0.], [10., -10., 0.], [0., 10., 0.]]];
    let tree = geometry_core::TMeshAABBTree3::build(&faces);
    let mesh = chaos::FTriangleMeshImplicitObject {
        tree: &tree,
        faces: &faces,
    };
    let hit = query
        .cast(&mesh, 500., |_| true)
        .ok_or("Crossed the floor")?;
    assert!((hit.distance - 2.).abs() < 1e-7 && hit.normal[2] > 0.99);
    assert!(query.cast(&mesh, 500., |_| false).is_none());
    Ok(())
}
