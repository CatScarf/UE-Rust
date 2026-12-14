#[path = "anim_blueprint.rs"]
mod anim_blueprint;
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

/// Sample authored vertices, the backwards seam and a moving input on the template skeleton.
fn blend_space(project: &Path, path: &Path, skeleton: &USkeleton) -> Result<(), String> {
    let asset = read_asset(path, ue_engine::blend_space::UBlendSpace::read)
        .map_err(|e| format!("Load locomotion: {e}"))?;
    let content = project
        .parent()
        .ok_or("Missing project path")?
        .join("Content");
    let reference = &skeleton.reference_skeleton;
    let mut instance = asset
        .bind(reference, |name| {
            let path = content
                .join(
                    name.strip_prefix("/Game/")
                        .ok_or("Expected game animation")?,
                )
                .with_extension("uasset");
            read_asset(&path, ue_engine::anim_sequence::UAnimSequence::read)
                .map_err(|e| format!("Sequence {name}: {e}"))
        })
        .map_err(|e| format!("Bind locomotion: {e}"))?;
    let mut pose = FCSPose::new(reference);
    for i in 0..instance.space.samples.len() {
        let sample = &instance.space.samples[i];
        let clip = sample.clip;
        instance
            .set_input(sample.input, true)
            .map_err(|e| format!("Sample {i}: {e}"))?;
        if instance.weights().len() != 1 || instance.weights()[0].clip != clip {
            return Err(format!("Incorrect vertex {i}"));
        }
    }
    instance
        .set_input([-180., 425.], true)
        .map_err(|e| format!("Left seam: {e}"))?;
    instance
        .evaluate(0.25, &mut pose)
        .map_err(|e| format!("Left pose: {e}"))?;
    let seam = pose.component().to_vec();
    instance
        .set_input([180., 425.], true)
        .map_err(|e| format!("Right seam: {e}"))?;
    instance
        .evaluate(0.25, &mut pose)
        .map_err(|e| format!("Right pose: {e}"))?;
    if seam != pose.component() {
        return Err("Discontinuous backwards locomotion".into());
    }
    instance
        .set_input([0., 425.], true)
        .map_err(|e| format!("Sync samples: {e}"))?;
    for phase in [0., 0.2, 0.5, 0.9, 1.] {
        let a = instance
            .marker_position(0, phase)
            .ok_or("Missing walk markers")?;
        let b = instance
            .marker_position(1, phase)
            .ok_or("Missing jog markers")?;
        if a.previous != b.previous || a.next != b.next || (a.fraction - b.fraction).abs() > 1e-6 {
            return Err(format!("Foot synchronization at {phase}: {a:?} / {b:?}"));
        }
    }
    let start = std::time::Instant::now();
    for step in 0..60 {
        let alpha = f64::from(step) / 60.;
        instance
            .set_input([360. * alpha - 180., 600. * alpha], false)
            .map_err(|e| format!("Move {step}: {e}"))?;
        instance.update_weights(1. / 60.);
        instance
            .evaluate(alpha, &mut pose)
            .map_err(|e| format!("Frame {step}: {e}"))?;
        let sum = instance.weights().iter().map(|v| v.weight).sum::<f64>();
        if (sum - 1.).abs() > 1e-6
            || !instance.duration().is_finite()
            || pose
                .component()
                .iter()
                .flat_map(|t| t.translation)
                .any(|v| !v.is_finite())
        {
            return Err(format!("Invalid blend at {step}"));
        }
    }
    eprintln!(
        "Animation BlendSpace samples={} cells={} clips={} frame={:?}",
        instance.space.samples.len(),
        instance.space.triangles.len(),
        instance.space.clips.len(),
        start.elapsed() / 60
    );
    Ok(())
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
    let blueprint = dir.join("../Anims/Unarmed/ABP_Unarmed.uasset");
    if blueprint
        .try_exists()
        .map_err(|e| format!("Locate animation blueprint: {e}"))?
    {
        anim_blueprint::run(project, &blueprint, &skeleton)
            .map_err(|e| format!("Animation blueprint: {e}"))?;
    }
    let path = dir.join("../Anims/Unarmed/BS_Idle_Walk_Run.uasset");
    if path
        .try_exists()
        .map_err(|e| format!("Locate blend space: {e}"))?
    {
        blend_space(project, &path, &skeleton).map_err(|e| format!("Locomotion blend: {e}"))?;
    }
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
