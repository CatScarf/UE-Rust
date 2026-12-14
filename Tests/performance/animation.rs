use core_uobject::package::FPackage;
use std::path::Path;
use ue_engine::{
    bone_pose::{FCSPose, FSkeletonToMeshLinkup},
    skeletal_mesh_model::FSkeletalMeshModel,
    skeleton::USkeleton,
};

/// Open an editor asset without retaining its serialized payload during the benchmark.
fn read_asset<T>(
    path: &Path,
    read: impl FnOnce(&[u8], &FPackage) -> Result<T, String>,
) -> Result<T, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
    let package = FPackage::read(&bytes).map_err(|e| format!("Package {}: {e}", path.display()))?;
    read(&bytes, &package).map_err(|e| format!("Asset {}: {e}", path.display()))
}

/// Measure pose interpolation and reduced skeleton mapping on the template's real characters.
pub fn run(project: &Path) -> Result<(), String> {
    let dir = project
        .parent()
        .ok_or("Missing project directory")?
        .join("Content/Characters/Mannequins/Meshes");
    let path = dir.join("SK_Mannequin.uasset");
    if !path
        .try_exists()
        .map_err(|e| format!("Locate mannequin: {e}"))?
    {
        return Ok(());
    }
    let skeleton =
        read_asset(&path, USkeleton::read).map_err(|e| format!("Load animation skeleton: {e}"))?;
    let reference = &skeleton.reference_skeleton;
    let mut source = FCSPose::new(reference);
    let bind = reference.ref_bone_pose();
    let mut poses = skeleton
        .anim_retarget_sources
        .values()
        .map(|v| v.reference_pose.as_slice());
    let a = poses.next().unwrap_or(bind);
    let b = poses.next().unwrap_or(bind);
    for file in ["SKM_Manny_Simple.uasset", "SKM_Quinn_Simple.uasset"] {
        let path = dir.join(file);
        if !path
            .try_exists()
            .map_err(|e| format!("Locate {file}: {e}"))?
        {
            continue;
        }
        let mut model = read_asset(&path, FSkeletalMeshModel::read)
            .map_err(|e| format!("Load imported geometry {file}: {e}"))?;
        let mesh = &mut model.mesh;
        mesh.bind(&skeleton)
            .map_err(|e| format!("Link {file}: {e}"))?;
        let links = FSkeletonToMeshLinkup::build(reference, &mesh.reference_skeleton)
            .map_err(|e| format!("Remap {file}: {e}"))?;
        let mesh = &model.mesh;
        let mut target = FCSPose::new(&mesh.reference_skeleton);
        let jump = dir.join("../Anims/Pistol/Jump/MM_Pistol_Jump_Start.uasset");
        let clip = if jump.try_exists().map_err(|e| format!("Check jump: {e}"))? {
            Some(
                read_asset(&jump, ue_engine::anim_sequence::UAnimSequence::read)
                    .map_err(|e| format!("Load jump: {e}"))?,
            )
        } else {
            None
        };
        super::skinning::run(&model, &skeleton, &links, clip)
            .map_err(|e| format!("Skin {file}: {e}"))?;
        let mut matched = 0;
        for i in 0..mesh.reference_skeleton.raw_count() {
            if let Some(j) = links.skeleton_index(i) {
                if links.mesh_index(j) != Some(i) {
                    return Err(format!("Invalid round trip for {file} bone {i}"));
                }
                matched += 1;
            }
        }
        let start = std::time::Instant::now();
        for frame in 0..120 {
            source
                .blend(a, b, f64::from(frame) / 119.)
                .map_err(|e| format!("Blend frame {frame}: {e}"))?;
            links
                .transfer(&source, &mut target)
                .map_err(|e| format!("Remap frame {frame}: {e}"))?;
            std::hint::black_box(target.component());
        }
        let elapsed = start.elapsed() / 120;
        if target
            .component()
            .iter()
            .flat_map(|p| p.translation)
            .any(|x| !x.is_finite())
        {
            return Err(format!("Nonfinite component pose in {file}"));
        }
        eprintln!(
            "Animation {}: skeleton={} poses={} mesh={} matched={matched} slots={} frame={elapsed:?}",
            mesh.name,
            reference.raw_count(),
            skeleton.anim_retarget_sources.len(),
            mesh.reference_skeleton.raw_count(),
            mesh.materials.len()
        );
    }
    Ok(())
}
