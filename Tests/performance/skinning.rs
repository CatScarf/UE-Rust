use ue_engine::{
    anim_sequence::UAnimSequence,
    bone_pose::{FCSPose, FSkeletonToMeshLinkup},
    skeletal_mesh_model::FSkeletalMeshModel,
    skeleton::USkeleton,
    skinned_mesh_cpu_skinning::FSkinnedMeshObjectCPUSkin,
};

/// Verify bind-pose invariance and real animation deformation for the full imported LOD.
pub fn run(
    model: &FSkeletalMeshModel,
    skeleton: &USkeleton,
    links: &FSkeletonToMeshLinkup,
    clip: Option<UAnimSequence>,
) -> Result<(), String> {
    let mut skin =
        FSkinnedMeshObjectCPUSkin::new(model).map_err(|e| format!("Prepare skin buffers: {e}"))?;
    let mut target = FCSPose::new(&model.mesh.reference_skeleton);
    let vertices = skin
        .skin_vertices(target.component())
        .map_err(|e| format!("Bind pose: {e}"))?;
    let lod = &model.lod0;
    if vertices.len() != lod.vertex_count || vertices.is_empty() || lod.indices.is_empty() {
        return Err("Incomplete skeletal geometry".into());
    }
    let mut error = 0.0_f32;
    for (v, raw) in vertices
        .iter()
        .zip(lod.sections.iter().flat_map(|s| &s.vertices))
    {
        for (p, q) in v.position.into_iter().zip(raw.position) {
            if !p.is_finite() {
                return Err("Nonfinite bind pose".into());
            }
            error = error.max((p - q).abs());
        }
    }
    if error > 0.001 {
        return Err(format!("Bind pose error {error} cm"));
    }
    let Some(clip) = clip else { return Ok(()) };
    let mut sequence = clip
        .bind(&skeleton.reference_skeleton)
        .map_err(|e| format!("Attach sequence: {e}"))?;
    let mut source = FCSPose::new(&skeleton.reference_skeleton);
    let mut first = Vec::new();
    let mut total = std::time::Duration::ZERO;
    for frame in 0..=sequence.sequence.last_frame {
        sequence
            .evaluate(frame as f64, &mut source)
            .map_err(|e| format!("Animation key {frame}: {e}"))?;
        links
            .transfer(&source, &mut target)
            .map_err(|e| format!("Animation link: {e}"))?;
        let start = std::time::Instant::now();
        let vertices = skin
            .skin_vertices(target.component())
            .map_err(|e| format!("Skin frame {frame}: {e}"))?;
        total += start.elapsed();
        if frame == 0 {
            first.extend(vertices.iter().map(|v| v.position))
        }
        if vertices.iter().any(|v| {
            v.position
                .iter()
                .chain(&v.tangent_z)
                .any(|n| !n.is_finite())
        }) {
            return Err(format!("Nonfinite deformation at {frame}"));
        }
    }
    let moved = first
        .iter()
        .zip(skin.vertices())
        .filter(|(p, v)| **p != v.position)
        .count();
    if moved == 0 {
        return Err("No vertices moved during jump".into());
    }
    eprintln!(
        "Skin {} vertices={} triangles={} moved={moved} bind_error={error}cm CPU={:?}",
        model.mesh.name,
        lod.vertex_count,
        lod.indices.len() / 3,
        total / (sequence.sequence.last_frame as u32 + 1)
    );
    Ok(())
}
