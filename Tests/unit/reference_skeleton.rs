use ue_core::transform::FTransform;
use ue_engine::{
    bone_pose::{FCSPose, FSkeletonToMeshLinkup},
    reference_skeleton::{FMeshBoneInfo, FReferenceSkeleton, FVirtualBone},
};

/// Verify parent closure, virtual targets and retargeting across a removed intermediate bone.
pub fn run() -> Result<(), String> {
    let bone = |name: &str, parent_index| FMeshBoneInfo {
        name: name.into(),
        export_name: name.into(),
        parent_index,
    };
    let local = |x| FTransform {
        translation: [x, 0., 0.],
        ..FTransform::identity()
    };
    let mut skeleton = FReferenceSkeleton::new(
        vec![
            bone("root", None),
            bone("arm", Some(0)),
            bone("hand", Some(1)),
        ],
        vec![local(1.), local(2.), local(3.)],
    )
    .map_err(|e| format!("Skeleton: {e}"))?;
    skeleton
        .rebuild_ref_skeleton(&[FVirtualBone {
            source: "root".into(),
            target: "hand".into(),
            name: "VB hand".into(),
        }])
        .map_err(|e| format!("Virtual link: {e}"))?;
    assert_eq!(skeleton.ensure_parents_exist(&[3]), Ok(vec![0, 1, 2, 3]));
    let mesh = FReferenceSkeleton::new(
        vec![bone("Root", None), bone("Hand", Some(0))],
        vec![local(0.); 2],
    )
    .map_err(|e| format!("Mesh bones: {e}"))?;
    let link =
        FSkeletonToMeshLinkup::build(&skeleton, &mesh).map_err(|e| format!("Bone link: {e}"))?;
    let mut pose = FCSPose::new(&skeleton);
    pose.local_mut()[1] = local(4.);
    pose.update_component_space();
    assert_eq!(pose.component()[3].translation, [8., 0., 0.]);
    let mut reduced = FCSPose::new(&mesh);
    link.transfer(&pose, &mut reduced)
        .map_err(|e| format!("Map hand: {e}"))?;
    assert_eq!(reduced.local()[1].translation, [7., 0., 0.]);
    assert_eq!(link.mesh_index(1), None);
    Ok(())
}
