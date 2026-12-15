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
    Ok(())
}
